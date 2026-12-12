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

use pyo3::{
    exceptions::{PyKeyError, PyRuntimeError, PyValueError},
    prelude::*,
};
use tcl_bigip_rest::{
    application::{Ingress, Release, Strategy},
    estate::{
        Authority, Backend, Error, Journal, JournalStore, Mode, Plan, PlanStep, VirtualTransaction,
        WeightedTarget,
    },
    lifecycle::{Change, CheckedChange, ObjectId, Observation, WriteResult},
};

#[pyclass(module = "f5orchestrator")]
pub(crate) struct FixtureRollout {
    plan: Plan,
    ingress: BTreeMap<String, Ingress>,
    backend: FixtureBackend,
    journal: Journal,
    checkpoint: FixtureCheckpoint,
}

#[pymethods]
impl FixtureRollout {
    /// Prepare a single blue/green stage over a simulated all-blue estate.
    #[staticmethod]
    fn from_json(manifest: &str) -> PyResult<Self> {
        let release: Release = serde_json::from_str(manifest)
            .map_err(|error| PyValueError::new_err(error.to_string()))?;
        if !matches!(release.rollout, Strategy::BlueGreen) {
            return Err(PyValueError::new_err(
                "the fixture requires the blue_green strategy",
            ));
        }
        let owner = release.topology.application.clone();
        let ingress = release.ingress.clone();
        let stage = release
            .plan()
            .map_err(|error| PyValueError::new_err(error.to_string()))?
            .pop()
            .ok_or_else(|| PyValueError::new_err("the release has no stage"))?;
        let plan = stage.estate;
        let values = plan
            .steps()
            .iter()
            .map(|step| {
                let id = &step.object.id;
                let value = plan
                    .allocation_before(id)
                    .unwrap_or(&step.object.desired)
                    .clone();
                (
                    id.clone(),
                    Observation::Present {
                        revision: "baseline".into(),
                        owner: Some(owner.clone()),
                        value,
                        restorable: true,
                    },
                )
            })
            .collect();
        Ok(Self {
            journal: Journal::new(&plan),
            plan,
            ingress,
            backend: FixtureBackend {
                values,
                ..FixtureBackend::default()
            },
            checkpoint: FixtureCheckpoint::default(),
        })
    }

    /// Apply the promotion. Optionally refuse the forward write at one site.
    #[pyo3(signature = (*, reject_site = None))]
    fn apply(&mut self, reject_site: Option<&str>) -> PyResult<RolloutOutcome> {
        self.backend.reject = reject_site
            .map(|site| self.site(site).map(|ingress| ingress.listener.clone()))
            .transpose()?;
        let result = VirtualTransaction::new(&self.plan, &mut self.backend, &mut self.checkpoint)
            .apply(&mut self.journal);
        match result {
            Ok(()) => Ok(self.outcome(None, Vec::new())),
            Err(Error::ApplyFailed { cause, pending }) => {
                Ok(self.outcome(Some(cause.to_string()), pending))
            }
            Err(error) => Err(PyRuntimeError::new_err(error.to_string())),
        }
    }

    /// Compensate a promotion and report any unresolved objects.
    fn rollback(&mut self) -> PyResult<RolloutOutcome> {
        let pending = VirtualTransaction::new(&self.plan, &mut self.backend, &mut self.checkpoint)
            .rollback(&mut self.journal)
            .map_err(|error| PyRuntimeError::new_err(error.to_string()))?;
        Ok(self.outcome(None, pending))
    }

    fn weights(&self, site: &str) -> PyResult<TrafficWeights> {
        let ingress = self.site(site)?;
        let Some(Observation::Present { value, .. }) = self.backend.values.get(&ingress.listener)
        else {
            return Err(PyRuntimeError::new_err("fixture ingress is unavailable"));
        };
        let weights: Vec<WeightedTarget> =
            serde_json::from_value(value["traffic_allocation"].clone())
                .map_err(|error| PyRuntimeError::new_err(error.to_string()))?;
        let weight = |id: &ObjectId| {
            weights
                .iter()
                .find(|target| &target.target == id)
                .map(|target| target.basis_points)
                .ok_or_else(|| PyRuntimeError::new_err("fixture allocation is incomplete"))
        };
        Ok(TrafficWeights {
            blue: weight(&ingress.blue)?,
            green: weight(&ingress.green)?,
        })
    }

    #[getter]
    fn writes(&self) -> Vec<WriteReceipt> {
        self.backend.writes.clone()
    }
}

impl FixtureRollout {
    fn site(&self, site: &str) -> PyResult<&Ingress> {
        self.ingress
            .get(site)
            .ok_or_else(|| PyKeyError::new_err(site.to_owned()))
    }

    fn outcome(&self, failure: Option<String>, pending: Vec<ObjectId>) -> RolloutOutcome {
        RolloutOutcome {
            mode: self.journal.mode().into(),
            failure,
            pending: pending.into_iter().map(ManagedObjectId).collect(),
        }
    }
}

#[pyclass(frozen, eq, from_py_object, module = "f5orchestrator")]
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum RolloutMode {
    Apply,
    Rollback,
    Complete,
    RolledBack,
}

impl From<Mode> for RolloutMode {
    fn from(mode: Mode) -> Self {
        match mode {
            Mode::Apply => Self::Apply,
            Mode::Rollback => Self::Rollback,
            Mode::Complete => Self::Complete,
            Mode::RolledBack => Self::RolledBack,
        }
    }
}

#[pyclass(frozen, from_py_object, module = "f5orchestrator")]
#[derive(Clone)]
pub(crate) struct ManagedObjectId(ObjectId);

#[pymethods]
impl ManagedObjectId {
    #[getter]
    fn authority(&self) -> &str {
        &self.0.authority
    }

    #[getter]
    fn path(&self) -> &str {
        &self.0.name
    }
}

#[pyclass(frozen, module = "f5orchestrator")]
pub(crate) struct RolloutOutcome {
    #[pyo3(get)]
    mode: RolloutMode,
    #[pyo3(get)]
    failure: Option<String>,
    #[pyo3(get)]
    pending: Vec<ManagedObjectId>,
}

#[pyclass(frozen, module = "f5orchestrator")]
pub(crate) struct TrafficWeights {
    #[pyo3(get)]
    blue: u16,
    #[pyo3(get)]
    green: u16,
}

#[pyclass(frozen, from_py_object, module = "f5orchestrator")]
#[derive(Clone)]
pub(crate) struct WriteReceipt {
    #[pyo3(get)]
    object: ManagedObjectId,
    #[pyo3(get)]
    restoring: bool,
    #[pyo3(get)]
    applied: bool,
}

#[derive(Default)]
struct FixtureBackend {
    values: BTreeMap<ObjectId, Observation>,
    fences: BTreeSet<String>,
    reject: Option<ObjectId>,
    writes: Vec<WriteReceipt>,
}

impl Backend for FixtureBackend {
    fn observe(&mut self, _: &Authority, object: &ObjectId) -> Result<Observation, String> {
        self.values
            .get(object)
            .cloned()
            .ok_or_else(|| "object is outside the fixture".into())
    }

    fn qualify(&mut self, _: &Authority, change: CheckedChange<'_>) -> Result<(), String> {
        change
            .operations()
            .map(|_| ())
            .ok_or_else(|| "fixture change has no inverse".into())
    }

    fn write(&mut self, authority: &Authority, change: CheckedChange<'_>) -> WriteResult {
        let Ok(fence) = change.cooperative_fence() else {
            return WriteResult::Refused("fixture baseline has no fence".into());
        };
        if self.observe(authority, change.object).as_ref() != Ok(change.expected)
            || self.fences.contains(fence.name())
        {
            return WriteResult::Refused("fixture baseline changed".into());
        }
        let restoring = !matches!(change.change, Change::Ensure(_));
        let applied = restoring || self.reject.as_ref() != Some(change.object);
        self.writes.push(WriteReceipt {
            object: ManagedObjectId(change.object.clone()),
            restoring,
            applied,
        });
        if !applied {
            return WriteResult::Refused("fixture rejected the site promotion".into());
        }
        let revision = format!("write-{}", self.writes.len());
        let next = match change.change {
            Change::Ensure(value) => Observation::Present {
                revision,
                value: value.clone(),
                owner: Some(change.owner.into()),
                restorable: true,
            },
            Change::Restore(Observation::Present {
                value,
                owner,
                restorable,
                ..
            }) => Observation::Present {
                revision,
                value: value.clone(),
                owner: owner.clone(),
                restorable: *restorable,
            },
            Change::Restore(_) | Change::Delete => Observation::VersionedAbsent { revision },
        };
        self.fences.insert(fence.name().to_owned());
        self.values.insert(change.object.clone(), next);
        WriteResult::Applied
    }

    fn verify(&mut self, _: &Authority, _: &PlanStep) -> Result<(), String> {
        Ok(())
    }

    fn verify_restored(
        &mut self,
        _: &Authority,
        _: &PlanStep,
        _: &Observation,
    ) -> Result<(), String> {
        Ok(())
    }

    fn drained(&mut self, _: &Authority, _: &PlanStep) -> Result<(), String> {
        Ok(())
    }
}

#[derive(Default)]
struct FixtureCheckpoint(Option<serde_json::Value>);

impl JournalStore for FixtureCheckpoint {
    fn checkpoint(&mut self, journal: &Journal) -> Result<(), String> {
        self.0 = Some(serde_json::to_value(journal).map_err(|error| error.to_string())?);
        Ok(())
    }
}

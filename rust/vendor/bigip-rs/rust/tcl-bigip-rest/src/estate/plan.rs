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
use serde_json::Value;
use tcl_bigip::value::ObjectMutation;

use super::allocation::Baseline;
use crate::lifecycle::{Change, CheckedChange, Kind, ObjectId, Observation};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthorityKind {
    Ltm,
    Dns,
    Waf,
    Firewall,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Authority {
    pub kind: AuthorityKind,
    pub writer: String,
    pub members: BTreeSet<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Object {
    pub id: ObjectId,
    pub desired: Value,
    #[serde(default)]
    pub requires: BTreeSet<ObjectId>,
    #[serde(default)]
    pub borrowed: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Site {
    pub name: String,
    pub listener: ObjectId,
    pub dns_member: ObjectId,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Manifest {
    pub application: String,
    pub revision: String,
    pub authorities: BTreeMap<String, Authority>,
    pub sites: Vec<Site>,
    pub publication: ObjectId,
    pub objects: Vec<Object>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct PlanStep {
    pub object: Object,
    pub activation: bool,
}

#[derive(Debug, thiserror::Error, Eq, PartialEq)]
pub enum PlanError {
    #[error("invalid estate plan: {0}")]
    Invalid(String),
    #[error("cyclic dependencies among {0:?}")]
    Cycle(Vec<ObjectId>),
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Plan {
    pub(crate) manifest: Manifest,
    pub(crate) steps: Vec<PlanStep>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) baselines: Vec<Baseline>,
}

impl Plan {
    /// Validate authority scope, service links and publication dependencies.
    ///
    /// # Errors
    /// Returns an error for an incomplete, ambiguous or cyclic plan.
    pub fn build(manifest: Manifest) -> Result<Self, PlanError> {
        if manifest.application.trim().is_empty()
            || manifest.revision.trim().is_empty()
            || manifest.sites.is_empty()
            || manifest.publication.kind != Kind::WideIp
        {
            return Err(invalid(
                "application, revision, sites and an A Wide IP are required",
            ));
        }
        let mut objects = BTreeMap::new();
        for object in &manifest.objects {
            validate_object(&manifest, object)?;
            if objects.insert(object.id.clone(), object).is_some() {
                return Err(invalid(format!("duplicate object {:?}", object.id)));
            }
        }
        let steps = order(&objects, &BTreeSet::from([&manifest.publication]))?;
        validate_publication(&manifest, &objects)?;
        Ok(Self {
            manifest,
            steps,
            baselines: Vec::new(),
        })
    }

    #[must_use]
    pub fn revision(&self) -> &str {
        &self.manifest.revision
    }

    #[must_use]
    pub fn steps(&self) -> &[PlanStep] {
        &self.steps
    }

    /// Summarise changes without exposing deployed or desired configuration values.
    #[must_use]
    pub fn preview(&self, observed: &BTreeMap<ObjectId, Observation>) -> Vec<PreviewStep> {
        let mut blocked = BTreeSet::new();
        self.steps
            .iter()
            .map(|step| {
                let (action, reason) = match observed.get(&step.object.id) {
                    Some(observation) if !self.allocation_matches(step, observation) => (
                        PreviewAction::Blocked,
                        Some("serving allocation differs from the stage baseline"),
                    ),
                    Some(observation)
                        if observation.usable() && self.matches(step, observation) =>
                    {
                        (PreviewAction::AlreadySatisfied, None)
                    }
                    Some(observation)
                        if !step.object.borrowed
                            && observation.reversible(&self.manifest.application) =>
                    {
                        let change = CheckedChange {
                            object: &step.object.id,
                            expected: observation,
                            owner: &self.manifest.application,
                            change: Change::Ensure(&step.object.desired),
                        };
                        if change.cooperative_fence().is_err() {
                            (PreviewAction::Blocked, Some("baseline has no revision or absence epoch for cooperative fencing"))
                        } else {
                            match change.operations().map(|operations| operations.forward) {
                                Some(ObjectMutation::Create(_)) => (PreviewAction::Create, None),
                                Some(ObjectMutation::Update(_)) => (PreviewAction::Update, None),
                                _ => (PreviewAction::Blocked, Some("unresolved object operation")),
                            }
                        }
                    }
                    None | Some(Observation::Unknown) => (
                        PreviewAction::Blocked,
                        Some("observation is missing or incomplete"),
                    ),
                    _ if step.object.borrowed => (
                        PreviewAction::Blocked,
                        Some("borrowed object differs from the required state"),
                    ),
                    _ => (
                        PreviewAction::Blocked,
                        Some("baseline ownership or restoration is unverified"),
                    ),
                };
                let (action, reason) = if action != PreviewAction::Blocked
                    && step.object.requires.iter().any(|id| blocked.contains(id))
                {
                    (PreviewAction::Blocked, Some("a dependency is blocked"))
                } else {
                    (action, reason)
                };
                if action == PreviewAction::Blocked {
                    blocked.insert(step.object.id.clone());
                }
                PreviewStep {
                    id: step.object.id.clone(),
                    requires: step.object.requires.clone(),
                    activation: step.activation,
                    action,
                    reason,
                }
            })
            .collect()
    }

    /// Observe through explicitly bound writer sources. A plan can use a mix
    /// of live and historical sources for preview.
    #[must_use]
    pub fn observe_sources(
        &self,
        sources: &BTreeMap<String, &dyn ReadSource>,
    ) -> BTreeMap<ObjectId, Observation> {
        self.steps
            .iter()
            .filter_map(|step| {
                let id = &step.object.id;
                let writer = &self.manifest.authorities[&id.authority].writer;
                sources.get(writer).map(|source| {
                    (
                        id.clone(),
                        source.observe_for_preview(writer, id, &step.object.desired),
                    )
                })
            })
            .collect()
    }

    /// Read explicitly bound drivers and preserve individual read failures.
    #[must_use]
    pub fn inspect(
        &self,
        drivers: &BTreeMap<String, &dyn crate::managed::ReadDriver>,
    ) -> BTreeMap<ObjectId, Result<Observation, crate::managed::ReadError>> {
        self.steps
            .iter()
            .filter_map(|step| {
                let id = &step.object.id;
                let writer = &self.manifest.authorities[&id.authority].writer;
                drivers
                    .get(writer)
                    .map(|driver| (id.clone(), driver.observe(writer, id, &step.object.desired)))
            })
            .collect()
    }

    /// Refresh the qualified projections through their designated management
    /// writers. Unavailable or unqualified reads stay unknown.
    #[must_use]
    #[cfg(not(target_family = "wasm"))]
    pub fn observe_appliances<T: crate::transport::Transport>(
        &self,
        devices: &BTreeMap<String, &crate::appliance::Appliance<T>>,
    ) -> BTreeMap<ObjectId, Observation> {
        self.steps
            .iter()
            .map(|step| {
                let id = &step.object.id;
                let writer = &self.manifest.authorities[&id.authority].writer;
                let observed = devices
                    .get(writer)
                    .and_then(|device| device.estate_observation(writer, id).ok())
                    .unwrap_or(Observation::Unknown);
                (id.clone(), observed)
            })
            .collect()
    }
}

/// An observation source for estate previews, independent of mutation.
pub trait ReadSource {
    fn observe_for_preview(&self, writer: &str, id: &ObjectId, desired: &Value) -> Observation;
}

#[cfg(not(target_family = "wasm"))]
impl<T: crate::transport::Transport> ReadSource for crate::appliance::Appliance<T> {
    fn observe_for_preview(&self, writer: &str, id: &ObjectId, _: &Value) -> Observation {
        self.estate_observation(writer, id)
            .unwrap_or(Observation::Unknown)
    }
}

#[derive(Debug, Serialize)]
pub struct PreviewStep {
    pub id: ObjectId,
    pub requires: BTreeSet<ObjectId>,
    pub activation: bool,
    pub action: PreviewAction,
    pub reason: Option<&'static str>,
}

#[derive(Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PreviewAction {
    Create,
    Update,
    AlreadySatisfied,
    Blocked,
}

fn validate_object(manifest: &Manifest, object: &Object) -> Result<(), PlanError> {
    use AuthorityKind::{Dns, Firewall, Ltm, Waf};
    let authority = manifest
        .authorities
        .get(&object.id.authority)
        .ok_or_else(|| invalid(format!("unknown authority {:?}", object.id.authority)))?;
    let expected = match object.id.kind {
        Kind::DnsServerVirtual | Kind::DnsPool | Kind::WideIp => Dns,
        Kind::WafPolicy => Waf,
        Kind::FirewallPolicy => Firewall,
        _ => Ltm,
    };
    if authority.kind != expected
        || authority.writer.trim().is_empty()
        || !authority.members.contains(&authority.writer)
        || authority.members.iter().any(|id| id.trim().is_empty())
        || object.id.partition.trim().is_empty()
        || object.id.name.trim().is_empty()
        || (expected == Ltm && !object.id.qualified_in_partition())
        || !object.desired.is_object()
    {
        return Err(invalid(format!(
            "invalid authority, identity or desired state for {:?}",
            object.id
        )));
    }
    if (object.id.kind == Kind::WideIp && object.id != manifest.publication)
        || (matches!(expected, Waf | Firewall) && !object.borrowed)
    {
        return Err(invalid(format!(
            "unsupported managed object {:?}",
            object.id
        )));
    }
    Ok(())
}

pub(super) fn order(
    objects: &BTreeMap<ObjectId, &Object>,
    activation: &BTreeSet<&ObjectId>,
) -> Result<Vec<PlanStep>, PlanError> {
    let mut pending = BTreeMap::new();
    let mut consumers = BTreeMap::<_, Vec<_>>::new();
    for (id, object) in objects {
        pending.insert(id, object.requires.len());
        for dependency in &object.requires {
            if !objects.contains_key(dependency) {
                return Err(invalid(format!("{id:?} depends on missing {dependency:?}")));
            }
            consumers.entry(dependency).or_default().push(id);
        }
    }
    let mut ready: BTreeSet<_> = pending
        .iter()
        .filter_map(|(&id, &count)| (count == 0).then_some((activation.contains(id), id)))
        .collect();
    let mut steps = Vec::new();
    while let Some((activate, id)) = ready.pop_first() {
        pending.remove(id);
        steps.push(PlanStep {
            object: objects[id].clone(),
            activation: activate,
        });
        for consumer in consumers.get(id).into_iter().flatten() {
            if let Some(count) = pending.get_mut(*consumer) {
                *count -= 1;
                if *count == 0 {
                    ready.insert((activation.contains(consumer), consumer));
                }
            }
        }
    }
    if pending.is_empty() {
        Ok(steps)
    } else {
        Err(PlanError::Cycle(pending.into_keys().cloned().collect()))
    }
}

fn validate_publication(
    manifest: &Manifest,
    objects: &BTreeMap<ObjectId, &Object>,
) -> Result<(), PlanError> {
    let Some(wide_ip) = objects.get(&manifest.publication) else {
        return Err(invalid("publication is missing"));
    };
    if wide_ip.borrowed
        || wide_ip.desired.get("record_type").and_then(Value::as_str) != Some("A")
        || wide_ip.requires.is_empty()
    {
        return Err(invalid(
            "publication must be a managed A Wide IP with DNS pools",
        ));
    }
    let mut linked_members = BTreeSet::new();
    for pool in &wide_ip.requires {
        if pool.kind != Kind::DnsPool || pool.authority != manifest.publication.authority {
            return Err(invalid(
                "Wide IP dependencies must be pools on its DNS authority",
            ));
        }
        let mut has_member = false;
        for member in &objects[pool].requires {
            if member.kind == Kind::DnsServerVirtual {
                if member.authority != pool.authority {
                    return Err(invalid("DNS pool member must be on the pool's authority"));
                }
                linked_members.insert(member.clone());
                has_member = true;
            }
        }
        if !has_member {
            return Err(invalid(
                "every published DNS pool requires at least one member",
            ));
        }
    }
    let mut names = BTreeSet::new();
    let mut listeners = BTreeSet::new();
    for site in &manifest.sites {
        if site.name.trim().is_empty()
            || !names.insert(&site.name)
            || !listeners.insert(&site.listener)
            || site.listener.kind != Kind::Virtual
            || !objects.contains_key(&site.listener)
            || !linked_members.remove(&site.dns_member)
            || !objects[&site.dns_member].requires.contains(&site.listener)
        {
            return Err(invalid(format!(
                "missing or ambiguous serving path for site {:?}",
                site.name
            )));
        }
        if !objects[&site.listener]
            .requires
            .iter()
            .any(|pool| pool.kind == Kind::Pool && pool.authority == site.listener.authority)
        {
            return Err(invalid(format!(
                "missing backend pool for site {:?}",
                site.name
            )));
        }
    }
    if !linked_members.is_empty() {
        return Err(invalid(
            "every advertised DNS member must identify a site listener",
        ));
    }
    let mut reachable = BTreeSet::new();
    let mut todo = vec![&manifest.publication];
    while let Some(id) = todo.pop() {
        if reachable.insert(id) {
            todo.extend(&objects[id].requires);
        }
    }
    if reachable.len() != objects.len() {
        return Err(invalid(
            "all objects must be dependencies of DNS publication",
        ));
    }
    Ok(())
}

fn invalid(message: impl Into<String>) -> PlanError {
    PlanError::Invalid(message.into())
}

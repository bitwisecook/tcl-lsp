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

//! Checked desired-state operations for BIG-IP objects.

mod artefacts;

pub use artefacts::{UcsCleanup, UcsCollectionError, UcsName, UcsReceipt};

use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use tcl_bigip::{
    schema::{
        CapabilityEvidence, CapabilityKey, DriverDialect, Operation, TargetDialect,
        default_registry,
    },
    value::{ListEdit, ListTransition, ObjectPath},
};
use ureq::http::Method;
use ureq::http::header::{ETAG, HeaderMap, HeaderValue, IF_MATCH};

use crate::api::{
    self, Api, Class, DeviceIdentity, ObjectRequest, Transaction, TransactionId, TransactionState,
    object_path,
};
use crate::transport::{Delivery, Transport};

const RULES: &str = "/mgmt/tm/ltm/rule";
const VIRTUALS: &str = "/mgmt/tm/ltm/virtual";

#[derive(Clone, Copy)]
struct Resource {
    collection: &'static str,
    kind: &'static str,
    field: &'static str,
    list: bool,
}

const RULE: Resource = Resource {
    collection: RULES,
    kind: "tm:ltm:rule:rulestate",
    field: "apiAnonymous",
    list: false,
};
const ATTACHMENTS: Resource = Resource {
    collection: VIRTUALS,
    kind: "tm:ltm:virtual:virtualstate",
    field: "rules",
    list: true,
};

struct WriteCapability {
    member: &'static str,
    version: &'static str,
    build: &'static str,
    kind: &'static str,
    operation: &'static str,
}

const WRITE_CAPABILITIES: &[WriteCapability] = &[];

#[derive(Clone, Debug)]
pub struct TransactionWait {
    pub timeout: Duration,
    pub poll_interval: Duration,
    pub cancellation: Cancellation,
}

impl Default for TransactionWait {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(30),
            poll_interval: Duration::from_millis(250),
            cancellation: Cancellation::default(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Cancellation(Arc<(Mutex<bool>, Condvar)>);

impl Cancellation {
    pub fn cancel(&self) {
        let (cancelled, wake) = &*self.0;
        if let Ok(mut cancelled) = cancelled.lock() {
            *cancelled = true;
            wake.notify_all();
        }
    }

    fn wait(&self, duration: Duration) -> bool {
        let (cancelled, wake) = &*self.0;
        let Ok(cancelled) = cancelled.lock() else {
            return false;
        };
        wake.wait_timeout_while(cancelled, duration, |cancelled| !*cancelled)
            .is_ok_and(|(cancelled, _)| !*cancelled)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Snapshot<T> {
    full_path: String,
    generation: Option<u64>,
    value: T,
    etag: Option<HeaderValue>,
    warning: Option<HeaderValue>,
    identity: Option<DeviceIdentity>,
    link_version: Option<String>,
}

impl<T> Snapshot<T> {
    #[must_use]
    pub fn full_path(&self) -> &str {
        &self.full_path
    }

    #[must_use]
    pub fn generation(&self) -> Option<u64> {
        self.generation
    }

    #[must_use]
    pub fn identity(&self) -> Option<&DeviceIdentity> {
        self.identity.as_ref()
    }

    #[must_use]
    pub fn link_version(&self) -> Option<&str> {
        self.link_version.as_deref()
    }

    #[must_use]
    pub fn warning(&self) -> Option<&HeaderValue> {
        self.warning.as_ref()
    }

    #[must_use]
    pub fn value(&self) -> &T {
        &self.value
    }
}

impl<T: PartialEq> Snapshot<T> {
    fn same_version(&self, other: &Self) -> bool {
        self.full_path == other.full_path
            && self.generation == other.generation
            && self.value == other.value
            && self.etag == other.etag
            && self.identity == other.identity
            && self.link_version == other.link_version
    }
}

pub type RuleSource = Snapshot<String>;
pub type Attachments = Snapshot<Vec<String>>;

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The first read already matched the desired state.
    Unchanged,
    /// The transaction completed and the readback matched.
    Applied(TransactionId),
    /// A completed transaction was followed by a different observed value.
    Superseded(TransactionId),
    /// Readback matched after a submission whose terminal status was unavailable.
    Reconciled(TransactionId),
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Api(#[from] api::Error),
    #[error("transaction was cancelled before submission")]
    Cancelled,
    #[error("the resource changed since it was read: {0}")]
    Conflict(String),
    #[error("the snapshot belongs to another device or build: {0}")]
    WrongDevice(String),
    #[error("no verified transactional write precondition for {0}")]
    Unprotected(String),
    #[error("transaction {id:?} was not submitted: {cause}; discard error: {discard:?}")]
    Unsubmitted {
        id: TransactionId,
        cause: Box<Self>,
        discard: Option<api::Error>,
    },
    #[error("transaction {id:?} was rejected: {reason}")]
    Rejected {
        id: TransactionId,
        reason: String,
        source: Option<api::Error>,
        discard: Option<api::Error>,
    },
    #[error("transaction {id:?} outcome is uncertain: {reason}")]
    Uncertain { id: TransactionId, reason: String },
}

pub struct Appliance<T> {
    api: Api<T>,
    identity: Option<DeviceIdentity>,
}

impl<T: Transport> Appliance<T> {
    #[must_use]
    pub fn new(api: Api<T>) -> Self {
        let identity = api.fixture_identity().map(|member| DeviceIdentity {
            member: member.into(),
            version: "fixture".into(),
            build: "fixture".into(),
        });
        Self { api, identity }
    }

    /// Connect and stamp subsequent snapshots with the appliance's identity.
    ///
    /// # Errors
    /// Returns an error when device identity cannot be verified.
    pub fn connect(api: Api<T>) -> Result<Self, Error> {
        let identity = Some(api.device_identity()?);
        Ok(Self { api, identity })
    }

    /// Identity established when this appliance session connected.
    #[must_use]
    pub fn identity(&self) -> Option<&DeviceIdentity> {
        self.identity.as_ref()
    }

    /// Access protocol operations on the same connection.
    #[must_use]
    pub fn api(&self) -> &Api<T> {
        &self.api
    }

    /// Read the exact deployed source for a fully qualified iRule path.
    ///
    /// # Errors
    /// Returns REST or object identity errors.
    pub fn rule_source(&self, path: &str) -> Result<RuleSource, Error> {
        self.read(RULE, path)
    }

    /// Read the ordered rules attached to a fully qualified virtual server.
    ///
    /// # Errors
    /// Returns REST or object identity errors.
    pub fn attachments(&self, path: &str) -> Result<Attachments, Error> {
        self.read(ATTACHMENTS, path)
    }

    /// Sample timing on the appliance that opened this session.
    ///
    /// # Errors
    /// Returns an error if identity or the timing response cannot be checked.
    pub fn profile_timing(&self, rule: &str) -> Result<crate::profile::TimingSample, Error> {
        validate_path(rule)?;
        let device = self
            .identity
            .as_ref()
            .ok_or_else(|| Error::WrongDevice(rule.into()))?;
        if self.api.device_identity()? != *device {
            return Err(Error::WrongDevice(rule.into()));
        }
        let timing = self.api.rule_timing(rule)?;
        if self.api.device_identity()? != *device {
            return Err(Error::WrongDevice(rule.into()));
        }
        Ok(crate::profile::TimingSample {
            device: device.clone(),
            timing,
        })
    }

    /// Observe verified LTM projections for an estate preview. Ownership and
    /// full-object restoration require independent inventory evidence.
    ///
    /// # Errors
    /// Returns REST or device-identity errors. Unqualified kinds are unknown.
    pub fn estate_observation(
        &self,
        expected_writer: &str,
        object: &crate::lifecycle::ObjectId,
    ) -> Result<crate::lifecycle::Observation, Error> {
        use crate::lifecycle::{Kind, Observation};
        if !matches!(object.kind, Kind::Rule | Kind::Virtual) {
            return Ok(Observation::Unknown);
        }
        let identity = self
            .identity
            .as_ref()
            .filter(|identity| identity.member == expected_writer)
            .ok_or_else(|| Error::WrongDevice(object.name.clone()))?;
        if self.api.device_identity()? != *identity || !object.qualified_in_partition() {
            return Err(Error::WrongDevice(object.name.clone()));
        }
        let resource = match object.kind {
            Kind::Rule => RULE,
            Kind::Virtual => ATTACHMENTS,
            _ => return Ok(Observation::Unknown),
        };
        let snapshot = match self.read::<Value>(resource, &object.name) {
            Err(Error::Api(error)) if error.class() == Some(Class::NotFound) => None,
            result => Some(result?),
        };
        if self.api.device_identity()? != *identity {
            return Err(Error::WrongDevice(object.name.clone()));
        }
        let Some(snapshot) = snapshot else {
            return Ok(Observation::Absent);
        };
        Ok(snapshot
            .generation
            .map_or(Observation::Unknown, |generation| Observation::Present {
                revision: format!(
                    "{}:{}:{}:{generation}",
                    identity.member, identity.version, identity.build
                ),
                owner: None,
                value: json!({ (resource.field): snapshot.value }),
                restorable: false,
            }))
    }

    /// Ensure an existing rule has the desired source without rewriting an
    /// already matching rule. The snapshot is the caller's edit baseline.
    ///
    /// # Errors
    /// Reports conflicts, unverified preconditions, and transaction failures.
    pub fn ensure_rule_source(
        &self,
        expected: &RuleSource,
        desired: &str,
        wait: &TransactionWait,
    ) -> Result<Outcome, Error> {
        self.ensure(RULE, expected, desired, wait)
    }

    /// Ensure a virtual has this exact ordered attachment list.
    ///
    /// # Errors
    /// Reports conflicts, unverified preconditions, and transaction failures.
    pub fn ensure_attachments(
        &self,
        expected: &Attachments,
        desired: &[String],
        wait: &TransactionWait,
    ) -> Result<Outcome, Error> {
        for path in desired {
            validate_path(path)?;
        }
        self.ensure(ATTACHMENTS, expected, desired, wait)
    }

    /// Plan a typed attachment edit against the selected virtual's snapshot.
    /// REST lowers both the edit and its inverse to exact ordered replacements.
    ///
    /// # Errors
    /// Returns an error for a snapshot from another device or an invalid
    /// attachment path in the before-image or the edit.
    pub fn plan_attachment_edit(
        &self,
        expected: &Attachments,
        edit: &ListEdit<ObjectPath>,
    ) -> Result<ListTransition<ObjectPath>, Error> {
        if expected.identity != self.identity {
            return Err(Error::WrongDevice(expected.full_path.clone()));
        }
        let entries = match edit {
            ListEdit::ReplaceAll(entries) | ListEdit::Add(entries) | ListEdit::Remove(entries) => {
                entries
            }
        };
        for entry in entries {
            typed_attachment_path(&entry.to_string())?;
        }
        let before = expected
            .value()
            .iter()
            .map(|path| typed_attachment_path(path))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(edit.plan(&before))
    }

    /// Look up observed REST behaviour for the connected build. This is
    /// independent of write qualification for the device and credentials.
    #[must_use]
    pub fn operation_evidence(&self, key: CapabilityKey<'_>) -> CapabilityEvidence {
        self.identity
            .as_ref()
            .map_or(CapabilityEvidence::Capture, |identity| {
                default_registry().operation_evidence(
                    TargetDialect {
                        release: &identity.version,
                        build: Some(&identity.build),
                        driver: DriverDialect::Rest { api_version: None },
                    },
                    key,
                )
            })
    }

    /// Evidence for the native replacement used by a planned attachment edit.
    #[must_use]
    pub fn attachment_edit_evidence(
        &self,
        plan: &ListTransition<ObjectPath>,
    ) -> CapabilityEvidence {
        self.operation_evidence(CapabilityKey {
            kind: "ltm_virtual",
            property: Some(ATTACHMENTS.field),
            operation: if plan.after.is_empty() {
                Operation::Clear
            } else {
                Operation::ReplaceAll
            },
        })
    }

    /// Apply a typed attachment edit using the existing checked replacement.
    ///
    /// # Errors
    /// Reports an invalid plan, conflict, unverified write capability or
    /// transaction failure.
    pub fn edit_attachments(
        &self,
        expected: &Attachments,
        edit: &ListEdit<ObjectPath>,
        wait: &TransactionWait,
    ) -> Result<Outcome, Error> {
        let plan = self.plan_attachment_edit(expected, edit)?;
        let desired: Vec<_> = plan.after.iter().map(ToString::to_string).collect();
        self.ensure_attachments(expected, &desired, wait)
    }

    fn read<V: DeserializeOwned>(
        &self,
        resource: Resource,
        path: &str,
    ) -> Result<Snapshot<V>, Error> {
        validate_path(path)?;
        let identity = self
            .identity
            .clone()
            .ok_or_else(|| Error::WrongDevice(path.into()))?;
        let mut target = object_path(resource.collection, path);
        if resource.list {
            target.push_str("?$select=fullPath,generation,rules");
        }
        let response = self.api.object(ObjectRequest {
            method: Method::GET,
            path: &target,
            payload: None,
            kind: resource.kind,
            full_path: Some(path),
            projected: resource.list,
        })?;
        let warning = response.headers().get("x-f5-api-status").cloned();
        let etag = response
            .headers()
            .get(ETAG)
            .filter(|value| strong_etag(value))
            .cloned();
        let mut object = response.into_body();
        let link_version = object
            .get("selfLink")
            .and_then(Value::as_str)
            .and_then(|link| link.parse::<ureq::http::Uri>().ok())
            .and_then(|uri| {
                uri.query()?.split('&').find_map(|value| {
                    value
                        .strip_prefix("ver=")
                        .filter(|version| !version.is_empty())
                        .map(str::to_owned)
                })
            });
        let generation = object.get("generation").and_then(Value::as_u64);
        let value = object
            .as_object_mut()
            .and_then(|object| object.remove(resource.field))
            .or_else(|| resource.list.then(|| json!([])))
            .ok_or_else(|| {
                api::Error::Response(format!("{path} did not return {}", resource.field))
            })?;
        let value = serde_json::from_value(value)
            .map_err(|error| api::Error::Response(error.to_string()))?;
        Ok(Snapshot {
            full_path: path.to_owned(),
            generation,
            value,
            etag,
            warning,
            identity: Some(identity),
            link_version,
        })
    }

    fn ensure<V, D>(
        &self,
        resource: Resource,
        expected: &Snapshot<V>,
        desired: &D,
        wait: &TransactionWait,
    ) -> Result<Outcome, Error>
    where
        V: DeserializeOwned + PartialEq<D> + PartialEq,
        D: Serialize + ?Sized,
    {
        let name = &expected.full_path;
        if expected.identity != self.identity {
            return Err(Error::WrongDevice(name.clone()));
        }
        let current: Snapshot<V> = self.read(resource, name)?;
        if current.value == *desired {
            return Ok(Outcome::Unchanged);
        }
        if !current.same_version(expected) {
            return Err(Error::Conflict(name.clone()));
        }
        let Some(etag) = current
            .etag
            .as_ref()
            .filter(|_| self.has_write_capability(resource))
        else {
            return Err(Error::Unprotected(name.clone()));
        };
        let path = object_path(resource.collection, name);
        let desired_payload = serde_json::to_value(desired)
            .map_err(|error| api::Error::Response(error.to_string()))?;
        let payload = json!({(resource.field): desired_payload});
        if !wait.cancellation.wait(Duration::ZERO) {
            return Err(Error::Cancelled);
        }
        let id = self.api.begin()?;
        let mut headers = HeaderMap::new();
        headers.insert(IF_MATCH, etag.clone());
        let queued = self
            .api
            .enqueue(id, Method::PATCH, &path, &payload, headers)
            .map_err(Error::from)
            .and_then(|()| {
                if !self.read::<V>(resource, name)?.same_version(&current) {
                    return Err(Error::Conflict(name.clone()));
                }
                if !wait.cancellation.wait(Duration::ZERO) {
                    return Err(Error::Cancelled);
                }
                Ok(())
            });
        if let Err(cause) = queued {
            return Err(Error::Unsubmitted {
                id,
                cause: Box::new(cause),
                discard: self.api.discard(id).err(),
            });
        }

        self.finish_commit::<V, D>(resource, name, desired, id, wait)
    }

    fn finish_commit<V, D>(
        &self,
        resource: Resource,
        name: &str,
        desired: &D,
        id: TransactionId,
        wait: &TransactionWait,
    ) -> Result<Outcome, Error>
    where
        V: DeserializeOwned + PartialEq<D>,
        D: ?Sized,
    {
        let status = self.wait_for_commit(id, wait);
        let status = match status {
            Ok(transaction)
                if matches!(
                    transaction.state,
                    TransactionState::Failed | TransactionState::RolledBack
                ) =>
            {
                return Err(Error::Rejected {
                    id,
                    reason: transaction
                        .failure_reason
                        .unwrap_or_else(|| format!("{:?}", transaction.state)),
                    source: None,
                    discard: None,
                });
            }
            Err(error) if error.delivery() == Delivery::NotSent => {
                return Err(Error::Unsubmitted {
                    id,
                    cause: Box::new(error.into()),
                    discard: self.api.discard(id).err(),
                });
            }
            Err(error)
                if error.class() == Some(Class::Rejected)
                    || matches!(error.class(), Some(Class::Denied | Class::Unauthenticated))
                    || error.authorization_refused() =>
            {
                let refused = matches!(error.class(), Some(Class::Denied | Class::Unauthenticated))
                    || error.authorization_refused();
                let discard = if refused {
                    self.api.discard(id).err()
                } else {
                    None
                };
                return Err(Error::Rejected {
                    id,
                    reason: error.to_string(),
                    source: Some(error),
                    discard,
                });
            }
            other => other,
        };
        let readback = self.read::<V>(resource, name);
        if readback
            .as_ref()
            .is_ok_and(|object| object.value == *desired)
        {
            return Ok(
                if status
                    .as_ref()
                    .is_ok_and(|transaction| transaction.state == TransactionState::Completed)
                {
                    Outcome::Applied(id)
                } else {
                    Outcome::Reconciled(id)
                },
            );
        }
        if readback.is_ok()
            && status
                .as_ref()
                .is_ok_and(|transaction| transaction.state == TransactionState::Completed)
        {
            return Ok(Outcome::Superseded(id));
        }
        let detail = match readback {
            Ok(_) => "desired value was not observed after submission".to_owned(),
            Err(error) => error.to_string(),
        };
        let reason = status.map_or_else(|error| format!("{error}; {detail}"), |_| detail.clone());
        Err(Error::Uncertain { id, reason })
    }

    fn has_write_capability(&self, resource: Resource) -> bool {
        let Some(identity) = &self.identity else {
            return false;
        };
        if self.api.fixture_if_match() {
            return true;
        }
        WRITE_CAPABILITIES.iter().any(|entry| {
            entry.member == identity.member
                && entry.version == identity.version
                && entry.build == identity.build
                && entry.kind == resource.kind
                && entry.operation == "transactional-patch"
        })
    }

    fn wait_for_commit(
        &self,
        id: TransactionId,
        wait: &TransactionWait,
    ) -> Result<Transaction, api::Error> {
        let started = Instant::now();
        let mut transaction = match self.api.commit(id) {
            Err(error) if error.delivery() == Delivery::MaybeDelivered => {
                self.api.transaction_state(id)?
            }
            result => result?,
        };
        loop {
            if matches!(
                transaction.state,
                TransactionState::Completed
                    | TransactionState::Failed
                    | TransactionState::RolledBack
            ) {
                return Ok(transaction);
            }
            let remaining = wait.timeout.saturating_sub(started.elapsed());
            if remaining.is_zero() {
                return Err(api::Error::Response(
                    "transaction did not reach a terminal state before the deadline".into(),
                ));
            }
            if !wait.cancellation.wait(remaining.min(wait.poll_interval)) {
                return Err(api::Error::Response(
                    "transaction polling was cancelled".into(),
                ));
            }
            if started.elapsed() >= wait.timeout {
                return Err(api::Error::Response(
                    "transaction did not reach a terminal state before the deadline".into(),
                ));
            }
            transaction = self.api.transaction_state(id)?;
        }
    }
}

fn typed_attachment_path(path: &str) -> Result<ObjectPath, api::Error> {
    validate_path(path)?;
    ObjectPath::parse_qualified(path).map_err(|error| api::Error::Response(error.to_string()))
}

fn validate_path(path: &str) -> Result<(), api::Error> {
    let qualified = path.strip_prefix('/').is_some_and(|path| {
        path.contains('/')
            && path
                .split('/')
                .all(|part| !part.is_empty() && !matches!(part, "." | ".."))
    });
    if !qualified || path.contains('~') {
        return Err(api::Error::Response(format!(
            "{path:?} is not a fully qualified object path"
        )));
    }
    Ok(())
}

fn strong_etag(value: &HeaderValue) -> bool {
    let value = value.as_bytes();
    value.len() >= 2
        && value.first() == Some(&b'"')
        && value.last() == Some(&b'"')
        && value[1..value.len() - 1]
            .iter()
            .all(|byte| *byte == 0x21 || (0x23..=0x7e).contains(byte) || *byte >= 0x80)
}

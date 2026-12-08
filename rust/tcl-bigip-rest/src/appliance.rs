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

pub use artefacts::{UcsCollectionError, UcsName};

use std::time::{Duration, Instant};

use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use ureq::http::Method;
use ureq::http::header::{ETAG, HeaderMap, HeaderValue, IF_MATCH};

use crate::api::{self, Api, TransactionId, TransactionState, object_path};
use crate::transport::Transport;

const RULES: &str = "/mgmt/tm/ltm/rule";
const VIRTUALS: &str = "/mgmt/tm/ltm/virtual";

/// Enable writes only after proving the precondition is enforced at commit
/// on the target build and for the resource being updated.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WriteProtection {
    #[default]
    Unverified,
    VerifiedTransactionalIfMatch,
}

#[derive(Clone, Copy, Debug)]
pub struct TransactionWait {
    pub timeout: Duration,
    pub poll_interval: Duration,
}

impl Default for TransactionWait {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(30),
            poll_interval: Duration::from_millis(250),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Snapshot<T> {
    full_path: String,
    generation: Option<u64>,
    value: T,
    etag: Option<HeaderValue>,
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
    pub fn value(&self) -> &T {
        &self.value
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
    /// Readback matched after a submission whose terminal status was unavailable.
    Reconciled(TransactionId),
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Api(#[from] api::Error),
    #[error("the resource changed since it was read: {0}")]
    Conflict(String),
    #[error("no verified transactional write precondition for {0}")]
    Unprotected(String),
    #[error("transaction {id:?} was not submitted: {cause}; discard error: {discard:?}")]
    Unsubmitted {
        id: TransactionId,
        cause: Box<Self>,
        discard: Option<api::Error>,
    },
    #[error("transaction {id:?} ended in {state:?}")]
    Rejected {
        id: TransactionId,
        state: TransactionState,
    },
    #[error("transaction {id:?} outcome is uncertain: {reason}")]
    Uncertain { id: TransactionId, reason: String },
}

pub struct Appliance<T> {
    api: Api<T>,
}

impl<T: Transport> Appliance<T> {
    #[must_use]
    pub fn new(api: Api<T>) -> Self {
        Self { api }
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
        self.read(RULES, path, "apiAnonymous")
    }

    /// Read the ordered rules attached to a fully qualified virtual server.
    ///
    /// # Errors
    /// Returns REST or object identity errors.
    pub fn attachments(&self, path: &str) -> Result<Attachments, Error> {
        self.read(VIRTUALS, path, "rules")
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
        protection: WriteProtection,
        wait: TransactionWait,
    ) -> Result<Outcome, Error> {
        self.ensure(RULES, "apiAnonymous", expected, desired, protection, wait)
    }

    /// Ensure a virtual has this exact ordered attachment list.
    ///
    /// # Errors
    /// Reports conflicts, unverified preconditions, and transaction failures.
    pub fn ensure_attachments(
        &self,
        expected: &Attachments,
        desired: &[String],
        protection: WriteProtection,
        wait: TransactionWait,
    ) -> Result<Outcome, Error> {
        for path in desired {
            validate_path(path)?;
        }
        self.ensure(VIRTUALS, "rules", expected, desired, protection, wait)
    }

    fn read<V: DeserializeOwned>(
        &self,
        collection: &str,
        path: &str,
        field: &str,
    ) -> Result<Snapshot<V>, Error> {
        validate_path(path)?;
        let response = self.api.json(
            Method::GET,
            &object_path(collection, path),
            None,
            HeaderMap::new(),
        )?;
        let etag = response
            .headers()
            .get(ETAG)
            .filter(|value| strong_etag(value))
            .cloned();
        let mut object = response.into_body();
        if object.get("fullPath").and_then(Value::as_str) != Some(path) {
            return Err(api::Error::Response(format!("response did not identify {path}")).into());
        }
        let generation = object.get("generation").and_then(Value::as_u64);
        let value = object
            .as_object_mut()
            .and_then(|object| object.remove(field))
            .ok_or_else(|| api::Error::Response(format!("{path} did not return {field}")))?;
        let value = serde_json::from_value(value)
            .map_err(|error| api::Error::Response(error.to_string()))?;
        Ok(Snapshot {
            full_path: path.to_owned(),
            generation,
            value,
            etag,
        })
    }

    fn ensure<V, D>(
        &self,
        collection: &str,
        field: &str,
        expected: &Snapshot<V>,
        desired: &D,
        protection: WriteProtection,
        wait: TransactionWait,
    ) -> Result<Outcome, Error>
    where
        V: DeserializeOwned + PartialEq<D> + PartialEq,
        D: Serialize + ?Sized,
    {
        let name = &expected.full_path;
        let current: Snapshot<V> = self.read(collection, name, field)?;
        if current.value == *desired {
            return Ok(Outcome::Unchanged);
        }
        if current != *expected {
            return Err(Error::Conflict(name.clone()));
        }
        let Some(etag) = current
            .etag
            .as_ref()
            .filter(|_| protection == WriteProtection::VerifiedTransactionalIfMatch)
        else {
            return Err(Error::Unprotected(name.clone()));
        };
        let path = object_path(collection, name);
        let desired_payload = serde_json::to_value(desired)
            .map_err(|error| api::Error::Response(error.to_string()))?;
        let payload = json!({(field): desired_payload});
        let id = self.api.begin()?;
        let mut headers = HeaderMap::new();
        headers.insert(IF_MATCH, etag.clone());
        let queued = self
            .api
            .enqueue(id, Method::PATCH, &path, &payload, headers)
            .map_err(Error::from)
            .and_then(|()| {
                if self.read::<V>(collection, name, field)? != current {
                    return Err(Error::Conflict(name.clone()));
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

        let status = self.wait_for_commit(id, wait);
        if let Ok(state @ (TransactionState::Failed | TransactionState::RolledBack)) = status {
            return Err(Error::Rejected { id, state });
        }
        let readback = self.read::<V>(collection, name, field);
        if readback
            .as_ref()
            .is_ok_and(|object| object.value == *desired)
        {
            return Ok(if status == Ok(TransactionState::Completed) {
                Outcome::Applied(id)
            } else {
                Outcome::Reconciled(id)
            });
        }
        let detail = match readback {
            Ok(_) => "desired value was not observed after submission".to_owned(),
            Err(error) => error.to_string(),
        };
        let reason = status.map_or_else(|error| format!("{error}; {detail}"), |_| detail.clone());
        Err(Error::Uncertain { id, reason })
    }

    fn wait_for_commit(
        &self,
        id: TransactionId,
        wait: TransactionWait,
    ) -> Result<TransactionState, String> {
        let started = Instant::now();
        let mut status = self
            .api
            .commit(id)
            .or_else(|_| self.api.transaction_state(id));
        loop {
            match status {
                Ok(
                    state @ (TransactionState::Completed
                    | TransactionState::Failed
                    | TransactionState::RolledBack),
                ) => return Ok(state),
                Ok(_) => {}
                Err(error) => return Err(error.to_string()),
            }
            let remaining = wait.timeout.saturating_sub(started.elapsed());
            if remaining.is_zero() {
                return Err(
                    "transaction did not reach a terminal state before the deadline".into(),
                );
            }
            std::thread::sleep(remaining.min(wait.poll_interval));
            status = self.api.transaction_state(id);
        }
    }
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

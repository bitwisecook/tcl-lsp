// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
// SPDX-License-Identifier: MIT

//! Backend-neutral reads used by estate planning.

#[cfg(not(target_family = "wasm"))]
mod connections;
mod monitors;
#[cfg(not(target_family = "wasm"))]
mod rest;
#[cfg(not(target_family = "wasm"))]
mod tmsh;

#[cfg(not(target_family = "wasm"))]
pub use connections::{
    Connection, ConnectionDriver, ConnectionQuery, ConnectionTable, Endpoint, LegCounters,
};
pub use monitors::{MonitorPolicy, MonitorPolicyError};
#[cfg(not(target_family = "wasm"))]
pub use rest::{EndpointRead, ReadShape, ReadValue};
#[cfg(not(target_family = "wasm"))]
pub use tmsh::{TmshDriver, TmshList, TmshTransport};

use serde_json::Value;

#[cfg(not(target_family = "wasm"))]
use crate::{
    api::Class,
    appliance::{self, Appliance},
    transport::{Delivery, Transport},
};
use crate::{
    archive::ArchiveDriver,
    lifecycle::{Kind, ObjectId, Observation},
};

#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[cfg(not(target_family = "wasm"))]
    #[error(transparent)]
    Rest(#[from] appliance::Error),
    #[error("{0}")]
    Driver(String),
}

#[cfg(not(target_family = "wasm"))]
impl ReadError {
    #[must_use]
    pub fn class(&self) -> Option<Class> {
        match self {
            Self::Rest(appliance::Error::Api(error)) => error.class(),
            _ => None,
        }
    }

    #[must_use]
    pub fn delivery(&self) -> Option<Delivery> {
        match self {
            Self::Rest(appliance::Error::Api(error)) => Some(error.delivery()),
            _ => None,
        }
    }
}

/// Read the projection used to compare a desired object with an observed one.
pub trait ReadDriver {
    /// # Errors
    /// Returns the original failure when the driver cannot complete the read.
    fn observe(
        &self,
        writer: &str,
        id: &ObjectId,
        projection: &Value,
    ) -> Result<Observation, ReadError>;
}

#[cfg(not(target_family = "wasm"))]
impl<T: Transport> ReadDriver for Appliance<T> {
    fn observe(
        &self,
        writer: &str,
        id: &ObjectId,
        projection: &Value,
    ) -> Result<Observation, ReadError> {
        projected(id.kind, projection, |_| {
            Ok(self.estate_observation(writer, id)?)
        })
    }
}

impl ReadDriver for ArchiveDriver {
    fn observe(
        &self,
        _: &str,
        id: &ObjectId,
        projection: &Value,
    ) -> Result<Observation, ReadError> {
        projected(id.kind, projection, |native| Ok(self.observe(id, native)))
    }
}

// Keep this mapping scoped by kind. Native names remain valid in old manifests.
const PROPERTY_NAMES: &[(Kind, &str, &str)] = &[
    (Kind::Rule, "source", "apiAnonymous"),
    (Kind::Virtual, "rule_paths", "rules"),
];

fn projected(
    kind: Kind,
    projection: &Value,
    observe: impl FnOnce(&Value) -> Result<Observation, ReadError>,
) -> Result<Observation, ReadError> {
    let Some(requested) = projection.as_object().filter(|fields| !fields.is_empty()) else {
        return Ok(Observation::Unknown);
    };
    let native = |field: &str| -> String {
        PROPERTY_NAMES
            .iter()
            .find(|&&(owner, managed, _)| owner == kind && managed == field)
            .map_or(field, |&(_, _, native)| native)
            .into()
    };
    let wire_fields: serde_json::Map<_, _> = requested
        .keys()
        .map(|key| (native(key), Value::Null))
        .collect();
    if wire_fields.len() != requested.len() {
        return Err(ReadError::Driver(
            "projection names the same property twice".into(),
        ));
    }
    let mut observed = observe(&Value::Object(wire_fields))?;
    if let Observation::Present { value, .. } = &mut observed {
        let Some(source) = value.as_object_mut() else {
            return Ok(Observation::Unknown);
        };
        let fields: Option<serde_json::Map<_, _>> = requested
            .keys()
            .map(|key| {
                source
                    .remove(&native(key))
                    .map(|field| (key.clone(), field))
            })
            .collect();
        let Some(fields) = fields else {
            return Ok(Observation::Unknown);
        };
        *value = Value::Object(fields);
    }
    Ok(observed)
}

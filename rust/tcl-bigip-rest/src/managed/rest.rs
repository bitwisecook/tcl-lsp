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

//! Managed response shapes for the native iControl REST driver.

use serde_json::Value;

use crate::{
    api::{Collection, DeviceIdentity, ObjectRequest},
    appliance::{Appliance, Error},
    http::{HeaderMap, Method, Response},
    routes::{EndpointPath, RouteCatalog},
    transport::Transport,
};

use super::{MonitorPolicy, ReadError};

/// An explicit decoding contract for one endpoint read.
#[derive(Clone, Copy, Debug)]
pub enum ReadShape<'a> {
    /// Verify the native kind and object identity.
    Object {
        kind: &'a str,
        full_path: &'a str,
        projected: bool,
    },
    /// Read all pages and verify item counts and the continuation origin.
    Collection { kind: &'a str },
    /// Read one native collection document without asserting completeness.
    CollectionPage { kind: &'a str },
    /// Verify the native kind and the presence of the statistics entries.
    Statistics { kind: &'a str },
    /// Verify the native kind of another JSON document.
    Document { kind: &'a str },
}

#[derive(Debug)]
pub struct EndpointRead {
    pub device: DeviceIdentity,
    pub value: ReadValue,
}

#[derive(Debug)]
pub enum ReadValue {
    Document(Response<Value>),
    Collection(Collection),
}

impl<T: Transport> Appliance<T> {
    /// Read the configured pool monitor policy as a portable expression.
    ///
    /// An omitted monitor field is known to mean disabled on the captured v21
    /// build. On other builds the omission leaves the policy unknown.
    ///
    /// # Errors
    /// Returns route, readback or monitor expression errors.
    pub fn pool_monitor_policy(&self, name: &str) -> Result<Option<MonitorPolicy>, ReadError> {
        let route = RouteCatalog::v21()
            .endpoint("/mgmt/tm/ltm/pool/{resource-id}")
            .ok_or_else(|| ReadError::Driver("pool endpoint is missing from the catalog".into()))?;
        let endpoint = route
            .bind(&[name])
            .map_err(|error| ReadError::Driver(error.to_string()))?;
        let result = self.read_endpoint(
            &endpoint,
            ReadShape::Object {
                kind: "tm:ltm:pool:poolstate",
                full_path: name,
                projected: false,
            },
        )?;
        let ReadValue::Document(response) = result.value else {
            return Err(ReadError::Driver("expected a pool object".into()));
        };
        match response.body().get("monitor") {
            Some(Value::String(expression)) => MonitorPolicy::parse(expression)
                .map(Some)
                .map_err(|error| ReadError::Driver(error.to_string())),
            None if route.read_semantics.iter().any(|rule| {
                rule.field == "monitor"
                    && rule.missing == "disabled"
                    && rule.release == result.device.version
                    && rule.build == result.device.build
            }) =>
            {
                Ok(Some(MonitorPolicy::Disabled))
            }
            None => Ok(None),
            Some(_) => Err(ReadError::Driver("pool monitor must be a string".into())),
        }
    }

    /// Apply a managed response contract to a catalogued native read.
    ///
    /// # Errors
    /// Returns a typed REST error or rejects a changed appliance identity.
    pub fn read_endpoint(
        &self,
        endpoint: &EndpointPath,
        shape: ReadShape<'_>,
    ) -> Result<EndpointRead, ReadError> {
        let path = endpoint.as_str();
        let wrong_device = || Error::WrongDevice(path.into());
        let device = self.identity().ok_or_else(wrong_device)?;
        if self.api().device_identity().map_err(Error::from)? != *device {
            return Err(wrong_device().into());
        }
        let api = self.api();
        let value = match shape {
            ReadShape::Object {
                kind,
                full_path,
                projected,
            } => api
                .object(ObjectRequest {
                    method: Method::GET,
                    path,
                    payload: None,
                    kind,
                    full_path: Some(full_path),
                    projected,
                })
                .map(ReadValue::Document),
            ReadShape::Collection { kind } => api.collection(path, kind).map(ReadValue::Collection),
            ReadShape::CollectionPage { kind }
            | ReadShape::Statistics { kind }
            | ReadShape::Document { kind } => api
                .json(Method::GET, path, None, HeaderMap::new(), |value| {
                    let shape_matches = match shape {
                        ReadShape::CollectionPage { .. } => {
                            value.get("items").is_some_and(Value::is_array)
                        }
                        ReadShape::Statistics { .. } => {
                            value.get("entries").is_some_and(Value::is_object)
                        }
                        _ => true,
                    };
                    shape_matches && value.get("kind").and_then(Value::as_str) == Some(kind)
                })
                .map(ReadValue::Document),
        }
        .map_err(Error::from)?;
        if self.api().device_identity().map_err(Error::from)? != *device {
            return Err(wrong_device().into());
        }
        Ok(EndpointRead {
            device: device.clone(),
            value,
        })
    }
}

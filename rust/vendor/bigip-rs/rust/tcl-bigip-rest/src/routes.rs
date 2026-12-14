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

//! Versioned iControl REST route discovery and native read requests.

use std::{collections::BTreeMap, sync::LazyLock};

use serde::Deserialize;

use crate::{
    api::{self, Api, DeviceIdentity, encode_component, object_id},
    http::{HeaderMap, Method, Response},
    transport::Transport,
};

static V21: LazyLock<RouteCatalog> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/v21-routes.json"))
        .expect("generated BIG-IP v21 route catalog")
});

/// Reference entries with evidence from each captured profile.
#[derive(Debug, Deserialize)]
pub struct RouteCatalog {
    pub profiles: BTreeMap<String, CaptureProfile>,
    routes: Vec<Endpoint>,
}

impl RouteCatalog {
    #[must_use]
    pub fn v21() -> &'static Self {
        &V21
    }

    /// Return capture contexts for the exact release and build.
    pub fn profiles_for<'a>(
        &'a self,
        identity: &'a DeviceIdentity,
    ) -> impl Iterator<Item = (&'a str, &'a CaptureProfile)> {
        self.profiles.iter().filter_map(|(name, profile)| {
            (profile.release == identity.version && profile.build == identity.build)
                .then_some((name.as_str(), profile))
        })
    }

    /// Sorted by the canonical path or template.
    #[must_use]
    pub fn endpoints(&self) -> &[Endpoint] {
        &self.routes
    }

    #[must_use]
    pub fn endpoint(&self, template: &str) -> Option<&Endpoint> {
        let index = self
            .routes
            .binary_search_by_key(&template, |endpoint| endpoint.path.as_str())
            .ok()?;
        self.routes.get(index)
    }
}

/// Recorded context for a suite of authenticated worker requests.
#[derive(Debug, Deserialize)]
pub struct CaptureProfile {
    pub release: String,
    pub build: String,
    pub role: String,
    pub partition: String,
    /// Manifest path relative to the v21 evidence bundle.
    pub source: String,
}

#[derive(Debug, Deserialize)]
pub struct Endpoint {
    path: String,
    #[serde(default)]
    pub captures: BTreeMap<String, RouteCapture>,
    #[serde(default)]
    pub templates: Vec<TemplateEvidence>,
    #[serde(default)]
    pub vendor: Vec<VendorReference>,
    #[serde(default)]
    pub lab: Vec<String>,
    #[serde(default)]
    pub read_semantics: Vec<ReadSemantics>,
}

#[derive(Debug, Deserialize)]
pub struct RouteCapture {
    pub classification: String,
    pub options_status: Option<u16>,
    pub api_status: Option<String>,
    pub media_type: Option<String>,
    pub allow: Vec<String>,
    pub exercised: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct TemplateEvidence {
    pub source: String,
    pub kind: String,
    pub documented: Vec<String>,
    pub advertised: Vec<String>,
    pub exercised: Vec<String>,
    pub evidence: String,
}

/// Interpretation of an omitted field for an exact release and build.
#[derive(Debug, Deserialize)]
pub struct ReadSemantics {
    pub field: String,
    pub missing: String,
    pub release: String,
    pub build: String,
    /// Transcript and line numbers relative to the LAB-02 evidence root.
    pub evidence: String,
}

#[derive(Debug, Deserialize)]
pub struct VendorReference {
    pub kind: String,
    pub methods: Vec<String>,
    pub source: String,
}

impl Endpoint {
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    #[must_use]
    pub fn has_v21_evidence(&self) -> bool {
        !self.captures.is_empty() || !self.templates.is_empty() || !self.lab.is_empty()
    }

    /// Bind one unescaped value per template component, in path order.
    /// Full paths such as `/Common/folder/object` use the BIG-IP object encoding.
    ///
    /// # Errors
    /// Returns an error for an incorrect number of values or an invalid segment.
    pub fn bind(&self, parameters: &[&str]) -> Result<EndpointPath, PathError> {
        let template = self
            .path
            .strip_prefix("/mgmt/")
            .ok_or(PathError::InvalidPath)?;
        let mut values = parameters.iter();
        let segments: Result<Vec<_>, _> = template
            .split('/')
            .map(|part| {
                if part.starts_with(['{', '<']) {
                    let value = values.next().ok_or(PathError::ParameterCount)?;
                    encode_parameter(value)
                } else if matches!(part, "" | "." | "..")
                    || !part.bytes().all(|byte| {
                        byte.is_ascii_alphanumeric()
                            || matches!(byte, b'-' | b'_' | b'.' | b'~' | b':')
                    })
                {
                    Err(PathError::InvalidPath)
                } else {
                    Ok(part.to_owned())
                }
            })
            .collect();
        let path = format!("/mgmt/{}", segments?.join("/"));
        if values.next().is_some() {
            return Err(PathError::ParameterCount);
        }
        Ok(EndpointPath(path))
    }
}

fn encode_parameter(value: &str) -> Result<String, PathError> {
    let relative = value.strip_prefix('/').unwrap_or(value);
    if value.contains('\\')
        || value.chars().any(char::is_control)
        || (!value.starts_with('/') && value.contains('/'))
        || relative
            .split('/')
            .any(|part| matches!(part, "" | "." | ".."))
    {
        return Err(PathError::InvalidParameter);
    }
    Ok(object_id(value))
}

#[derive(Debug, thiserror::Error, Eq, PartialEq)]
pub enum PathError {
    #[error("route arguments do not match the endpoint template")]
    ParameterCount,
    #[error("invalid BIG-IP route argument")]
    InvalidParameter,
    #[error("catalog entry does not resolve to an origin-relative management path")]
    InvalidPath,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EndpointPath(String);

impl EndpointPath {
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Replace the query with encoded native option names and values.
    #[must_use]
    pub fn with_query(&self, pairs: &[(&str, &str)]) -> Self {
        let path = self
            .0
            .split_once('?')
            .map_or(self.as_str(), |(path, _)| path);
        if pairs.is_empty() {
            return Self(path.to_owned());
        }
        let query = pairs
            .iter()
            .map(|(key, value)| {
                format!(
                    "{}={}",
                    encode_component(key, false),
                    encode_component(value, false)
                )
            })
            .collect::<Vec<_>>()
            .join("&");
        Self(format!("{path}?{query}"))
    }
}

/// Native requests for inspecting a catalogued route.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InspectMethod {
    Get,
    Head,
    Options,
}

impl<T: Transport> Api<T> {
    /// Preserve the appliance's status, headers and body for a catalogued route.
    ///
    /// # Errors
    /// Returns request or transport errors. HTTP responses retain their raw status.
    pub fn inspect_endpoint(
        &self,
        endpoint: &EndpointPath,
        method: InspectMethod,
    ) -> Result<Response<Vec<u8>>, api::Error> {
        let method = match method {
            InspectMethod::Get => Method::GET,
            InspectMethod::Head => Method::HEAD,
            InspectMethod::Options => Method::OPTIONS,
        };
        self.request(method, endpoint.as_str(), None, "*/*", HeaderMap::new())
    }
}

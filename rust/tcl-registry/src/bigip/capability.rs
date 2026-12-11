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

//! Version-scoped evidence for native BIG-IP object operations.

/// Native interface used by a managed driver.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DriverDialect<'a> {
    /// iControl REST with its default API or an explicit requested version.
    Rest {
        /// Explicit version in the request, if present.
        api_version: Option<&'a str>,
    },
    /// iControl SOAP with an identified API version, when available.
    Soap {
        /// SOAP API version, if identified.
        api_version: Option<&'a str>,
    },
    /// Native tmsh.
    Tmsh,
    /// Historical SCF, UCS or `QKView` configuration.
    Archive,
}

/// Reported TMOS version and exact build for a driver session.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TargetDialect<'a> {
    /// Reported TMOS release, as supplied by the target.
    pub release: &'a str,
    /// The build can be absent in historical metadata.
    pub build: Option<&'a str>,
    /// Native interface and API version used by the driver.
    pub driver: DriverDialect<'a>,
}

/// An operation distinguishable in native capability evidence.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Operation {
    /// Create a new object.
    Create,
    /// Write a scalar field.
    Set,
    /// Replace a collection with a nonempty collection.
    ReplaceAll,
    /// Explicitly empty a collection.
    Clear,
    /// Add entries to a collection.
    Add,
    /// Remove entries from a collection.
    Remove,
    /// Delete an object.
    Delete,
}

/// The object or property and operation whose native behaviour is in question.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CapabilityKey<'a> {
    /// Canonical kind from the BIG-IP object registry.
    pub kind: &'a str,
    /// Canonical property name, or `None` for an object-level operation.
    pub property: Option<&'a str>,
    /// Native operation semantics to find.
    pub operation: Operation,
}

/// Evidence about native behaviour. This carries no permission to write.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CapabilityEvidence {
    /// The operation was observed in the cited transcript.
    Observed {
        /// Repository-relative evidence document and section.
        transcript: &'static str,
    },
    /// The operation needs a lab capture on this target.
    Capture,
}

struct Row {
    target: TargetDialect<'static>,
    key: CapabilityKey<'static>,
    transcript: &'static str,
}

const OBSERVATIONS: &[Row] = &[Row {
    target: TargetDialect {
        release: "21.1.0.1",
        build: Some("0.0.26"),
        driver: DriverDialect::Rest { api_version: None },
    },
    key: CapabilityKey {
        kind: "ltm_virtual",
        property: Some("rules"),
        operation: Operation::ReplaceAll,
    },
    transcript: "docs/design/f5/bigip-21-rest-api-roles.md#step-1-fetch-and-attach",
}];

impl super::BigipRegistry {
    /// Look up native evidence by exact target, field and operation.
    /// Use `Clear` for an empty replacement. Schema availability, module
    /// provisioning, credential permissions and transaction protection are
    /// separate inputs to managed write qualification.
    #[must_use]
    pub fn operation_evidence(
        &self,
        target: TargetDialect<'_>,
        key: CapabilityKey<'_>,
    ) -> CapabilityEvidence {
        if !self.get(key.kind).is_some_and(|spec| {
            key.property
                .is_none_or(|name| spec.properties.iter().any(|property| property.name == name))
        }) {
            return CapabilityEvidence::Capture;
        }
        OBSERVATIONS
            .iter()
            .find(|row| row.target == target && row.key == key)
            .map_or(CapabilityEvidence::Capture, |row| {
                CapabilityEvidence::Observed {
                    transcript: row.transcript,
                }
            })
    }
}

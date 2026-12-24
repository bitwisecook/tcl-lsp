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

//! Versioned compiler-check payload transport for LSP, CLI and MCP consumers.
//!
//! Names travel as byte arrays. Decoding checks the version, the code and the
//! code's payload family; it never rebuilds a compiler payload or source sink.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tcl_core_types::DiagCode;
use tcl_diagnostics::compiler_checks::{CheckPayload, CheckPayloadKind, Diagnostic};
use tcl_registry::types::TclType;

const VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum RepresentationDescription {
    String,
    Int,
    Double,
    Boolean,
    List,
    Dict,
    ByteArray,
    Numeric,
    Object,
    Channel,
}

impl From<TclType> for RepresentationDescription {
    fn from(original: TclType) -> Self {
        match original {
            TclType::String => Self::String,
            TclType::Int => Self::Int,
            TclType::Double => Self::Double,
            TclType::Boolean => Self::Boolean,
            TclType::List => Self::List,
            TclType::Dict => Self::Dict,
            TclType::ByteArray => Self::ByteArray,
            TclType::Numeric => Self::Numeric,
            TclType::Object => Self::Object,
            TclType::Channel => Self::Channel,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum PayloadDescription {
    ConstantBranch {
        value: bool,
    },
    Redundancy {
        first_start: u32,
        first_end: u32,
        expression: Vec<u8>,
    },
    Representation {
        variable: Vec<u8>,
        from_type: RepresentationDescription,
        to_type: RepresentationDescription,
        command: Vec<u8>,
        in_loop: bool,
    },
    Oscillation {
        variable: Vec<u8>,
        first_type: RepresentationDescription,
        second_type: RepresentationDescription,
    },
    SharedCopy {
        variable: Vec<u8>,
        shared_with: Vec<u8>,
        command: Vec<u8>,
    },
    Taint {
        variable: Vec<u8>,
        sink_command: Vec<u8>,
    },
    PathConcatenation {
        variable: Vec<u8>,
    },
    UnnormalisedGetter {
        command: Vec<u8>,
    },
    UnguardedDrop {
        command: Vec<u8>,
    },
    UnguardedDnsReturn,
    EventWithoutCollect {
        event: Vec<u8>,
        side: Vec<u8>,
        collect_commands: Vec<Vec<u8>>,
    },
    PayloadWithoutCollect {
        protocol: Vec<u8>,
        side: Vec<u8>,
    },
    CollectWithoutRelease {
        protocol: Vec<u8>,
        side: Vec<u8>,
    },
    ReleaseWithoutCollect {
        protocol: Vec<u8>,
        side: Vec<u8>,
    },
    ContextAfterResponse {
        command: Vec<u8>,
        event: Vec<u8>,
    },
    RepeatedResponse {
        command: Vec<u8>,
        event: Vec<u8>,
    },
    GenericStaticName {
        source_name: Vec<u8>,
        pattern_name: Vec<u8>,
    },
    HoistableAssignment {
        variable: Vec<u8>,
    },
    RepeatedDecode {
        command: Vec<u8>,
    },
}

fn bytes(name: &str) -> Vec<u8> {
    name.as_bytes().to_vec()
}

impl TryFrom<&CheckPayload> for PayloadDescription {
    type Error = &'static str;

    fn try_from(original: &CheckPayload) -> Result<Self, Self::Error> {
        Ok(match original {
            CheckPayload::ConstantBranch { value } => Self::ConstantBranch { value: *value },
            CheckPayload::Redundancy {
                first_span,
                expression,
            } => Self::Redundancy {
                first_start: first_span.start(),
                first_end: first_span.end(),
                expression: bytes(expression),
            },
            CheckPayload::Representation {
                variable,
                from_type,
                to_type,
                command,
                in_loop,
            } => Self::Representation {
                variable: bytes(variable),
                from_type: (*from_type).into(),
                to_type: (*to_type).into(),
                command: bytes(command),
                in_loop: *in_loop,
            },
            CheckPayload::Oscillation {
                variable,
                first_type,
                second_type,
            } => Self::Oscillation {
                variable: bytes(variable),
                first_type: (*first_type).into(),
                second_type: (*second_type).into(),
            },
            CheckPayload::SharedCopy {
                variable,
                shared_with,
                command,
            } => Self::SharedCopy {
                variable: bytes(variable),
                shared_with: bytes(shared_with),
                command: bytes(command),
            },
            CheckPayload::Taint(subject) => Self::Taint {
                variable: bytes(subject.variable()),
                sink_command: bytes(subject.sink_command()),
            },
            CheckPayload::PathConcatenation { variable } => Self::PathConcatenation {
                variable: bytes(variable),
            },
            CheckPayload::Library(payload) => Self::from_library(payload)?,
        })
    }
}

impl PayloadDescription {
    fn from_library(
        payload: &tcl_model::diagnostic::LibraryCheckPayload,
    ) -> Result<Self, &'static str> {
        fn name_bytes(value: &Value) -> Result<Value, &'static str> {
            value
                .as_str()
                .map(|name| serde_json::json!(name.as_bytes()))
                .ok_or("a library payload name must be a string")
        }

        let mut data = payload
            .data
            .as_object()
            .cloned()
            .ok_or("a library payload must be an object")?;
        for (field, value) in &mut data {
            if field == "kind" {
                continue;
            }
            *value = match value {
                Value::Array(values) => {
                    Value::Array(values.iter().map(name_bytes).collect::<Result<_, _>>()?)
                }
                _ => name_bytes(value)?,
            };
        }
        let description: Self =
            serde_json::from_value(Value::Object(data)).map_err(|_| "invalid library payload")?;
        if description.kind() != CheckPayloadKind::Library(payload.code) {
            return Err("diagnostic code does not match the library payload");
        }
        Ok(description)
    }

    const fn kind(&self) -> CheckPayloadKind {
        match self {
            Self::ConstantBranch { .. } => CheckPayloadKind::ConstantBranch,
            Self::Redundancy { .. } => CheckPayloadKind::Redundancy,
            Self::Representation { .. } => CheckPayloadKind::Representation,
            Self::Oscillation { .. } => CheckPayloadKind::Oscillation,
            Self::SharedCopy { .. } => CheckPayloadKind::SharedCopy,
            Self::Taint { .. } => CheckPayloadKind::Taint,
            Self::PathConcatenation { .. } => CheckPayloadKind::PathConcatenation,
            Self::UnnormalisedGetter { .. } => CheckPayloadKind::Library(DiagCode::Irule3102),
            Self::UnguardedDrop { .. } => CheckPayloadKind::Library(DiagCode::Irule5002),
            Self::UnguardedDnsReturn => CheckPayloadKind::Library(DiagCode::Irule5004),
            Self::EventWithoutCollect { .. } => CheckPayloadKind::Library(DiagCode::Irule1005),
            Self::PayloadWithoutCollect { .. } => CheckPayloadKind::Library(DiagCode::Irule1006),
            Self::CollectWithoutRelease { .. } => CheckPayloadKind::Library(DiagCode::Irule1007),
            Self::ReleaseWithoutCollect { .. } => CheckPayloadKind::Library(DiagCode::Irule1008),
            Self::ContextAfterResponse { .. } => CheckPayloadKind::Library(DiagCode::Irule1201),
            Self::RepeatedResponse { .. } => CheckPayloadKind::Library(DiagCode::Irule1202),
            Self::GenericStaticName { .. } => CheckPayloadKind::Library(DiagCode::Irule4002),
            Self::HoistableAssignment { .. } => CheckPayloadKind::Library(DiagCode::Irule4004),
            Self::RepeatedDecode { .. } => CheckPayloadKind::Library(DiagCode::Irule4006),
        }
    }
}

/// Serialised compiler-check payload, shared by every protocol adapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CheckPayloadData {
    version: u32,
    code: String,
    payload: PayloadDescription,
    /// Process-local source-advice handle, when the issuer retained one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source_advice: Option<Value>,
}

impl CheckPayloadData {
    /// Project the issuer's typed payload; the message is never read.
    #[must_use]
    pub fn from_diagnostic(diagnostic: &Diagnostic) -> Option<Self> {
        Some(Self {
            version: VERSION,
            code: diagnostic.code.as_str().to_owned(),
            payload: PayloadDescription::try_from(&diagnostic.evidence.payload).ok()?,
            source_advice: None,
        })
    }

    /// Attach the process-local source-advice handle.
    #[must_use]
    pub fn with_source_advice(mut self, handle: Value) -> Self {
        self.source_advice = (!handle.is_null()).then_some(handle);
        self
    }

    /// Decode data for `code`. A future version, a different code, or a
    /// payload family the contract does not assign to `code` stays unknown.
    #[must_use]
    pub fn from_value(value: &Value, code: &str) -> Option<Self> {
        let data: Self = serde_json::from_value(value.clone()).ok()?;
        let expected = code.parse::<DiagCode>().ok()?;
        (data.version == VERSION && data.code == code && data.payload.kind().accepts(expected))
            .then_some(data)
    }

    /// Encode for an adapter.
    #[must_use]
    pub fn to_value(&self) -> Option<Value> {
        serde_json::to_value(self).ok()
    }

    /// Diagnostic code.
    #[must_use]
    pub fn code(&self) -> &str {
        &self.code
    }

    /// Payload family.
    #[must_use]
    pub const fn kind(&self) -> CheckPayloadKind {
        self.payload.kind()
    }

    /// Process-local source-advice handle, if one was attached.
    #[must_use]
    pub const fn source_advice(&self) -> Option<&Value> {
        self.source_advice.as_ref()
    }

    /// Whether this is exactly the issuer payload's projection.
    #[must_use]
    pub fn describes(&self, payload: &CheckPayload) -> bool {
        PayloadDescription::try_from(payload).is_ok_and(|description| self.payload == description)
    }
}

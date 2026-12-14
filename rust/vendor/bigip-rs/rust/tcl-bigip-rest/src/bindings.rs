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

//! Versioned, offline requests for language bindings and Wasm hosts.
//!
//! ```
//! use tcl_bigip_rest::bindings::invoke;
//!
//! let json = invoke(r#"{"version":1,"operation":"monitor_policy","input":"/Common/tcp"}"#)?;
//! let response: serde_json::Value = serde_json::from_str(&json)?;
//! assert_eq!(response["result"]["mode"], "all_of");
//! # Ok::<(), serde_json::Error>(())
//! ```

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    application::{Release, Stage},
    estate::{Manifest, Plan},
    lifecycle::{ObjectId, Observation},
    managed::MonitorPolicy,
    profile::{RecordOrder, ReplayScope, disassemble, replay},
};

pub const MAX_REQUEST_BYTES: usize = 16 * 1024 * 1024;
pub const VERSION: u32 = 1;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    version: u32,
    operation: String,
    input: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EstateInput {
    manifest: Manifest,
    #[serde(default)]
    observed: Vec<Observed>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observed {
    id: ObjectId,
    observation: Observation,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReplayInput {
    virtual_path: String,
    rule: String,
    event: String,
    records: String,
    #[serde(default)]
    newest_first: bool,
}

#[derive(Serialize)]
struct Failure {
    code: &'static str,
    message: String,
}

/// Dispatch one request. The returned JSON always carries the protocol version.
///
/// # Errors
/// Returns a serialization error if the envelope could not be encoded.
pub fn invoke(request: &str) -> serde_json::Result<String> {
    invoke_bytes(request.as_bytes())
}

/// Dispatch a UTF-8 JSON request received as raw bytes.
///
/// # Errors
/// Returns a serialization error if the envelope could not be encoded.
pub fn invoke_bytes(request: &[u8]) -> serde_json::Result<String> {
    let result = if request.len() > MAX_REQUEST_BYTES {
        Err(Failure {
            code: "request_too_large",
            message: "requests are limited to 16 MiB".into(),
        })
    } else {
        serde_json::from_slice(request)
            .map_err(invalid)
            .and_then(dispatch)
    };
    match result {
        Ok(value) => serde_json::to_string(&json!({"version": VERSION, "result": value})),
        Err(error) => serde_json::to_string(&json!({"version": VERSION, "error": error})),
    }
}

fn dispatch(request: Request) -> Result<Value, Failure> {
    if request.version != VERSION {
        return Err(Failure {
            code: "unsupported_version",
            message: format!("expected version {VERSION}, received {}", request.version),
        });
    }
    match request.operation.as_str() {
        "application_plan" => {
            application_preview(serde_json::from_value(request.input).map_err(invalid)?)
                .map_err(invalid)
        }
        "estate_preview" => {
            let input: EstateInput = serde_json::from_value(request.input).map_err(invalid)?;
            let plan = Plan::build(input.manifest).map_err(invalid)?;
            let mut observed = BTreeMap::new();
            for entry in input.observed {
                if observed.insert(entry.id, entry.observation).is_some() {
                    return Err(invalid("duplicate estate observation"));
                }
            }
            serde_json::to_value(plan.preview(&observed)).map_err(invalid)
        }
        "monitor_policy" => {
            let expression: String = serde_json::from_value(request.input).map_err(invalid)?;
            Ok(MonitorPolicy::parse(&expression)
                .map_err(invalid)?
                .projection())
        }
        "profile_replay" => {
            let input: ReplayInput = serde_json::from_value(request.input).map_err(invalid)?;
            let order = if input.newest_first {
                RecordOrder::NewestFirst
            } else {
                RecordOrder::OldestFirst
            };
            let scope = ReplayScope {
                virtual_path: &input.virtual_path,
                rule: &input.rule,
                event: &input.event,
            };
            serde_json::to_value(replay(&input.records, &scope, order)).map_err(invalid)
        }
        "profile_disassemble" => {
            let bytecode: String = serde_json::from_value(request.input).map_err(invalid)?;
            serde_json::to_value(disassemble(&bytecode).map_err(invalid)?).map_err(invalid)
        }
        _ => Err(Failure {
            code: "unknown_operation",
            message: format!("unknown operation {}", request.operation),
        }),
    }
}

/// Render the same offline application preview used by the command line.
///
/// # Errors
/// Rejects an invalid release or topology.
pub fn application_preview(release: Release) -> Result<Value, crate::application::Error> {
    let application = release.topology.application.clone();
    let blue = release.blue_revision.clone();
    let green = release.green_revision.clone();
    let stages: Vec<_> = release.plan()?.iter().map(stage_preview).collect();
    Ok(
        json!({"application": application, "blue_revision": blue, "green_revision": green, "stages": stages}),
    )
}

fn stage_preview(stage: &Stage) -> Value {
    let steps: Vec<_> = stage.estate.steps().iter().map(|step| {
        json!({"id": step.object.id, "requires": step.object.requires, "activation": step.activation})
    }).collect();
    json!({
        "stage": stage.number, "promotion": stage.promotion, "estate_revision": stage.estate.revision(),
        "allocations": stage.allocations, "steps": steps,
    })
}

fn invalid(error: impl std::fmt::Display) -> Failure {
    Failure {
        code: "invalid_request",
        message: error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_protocol_previews_an_application_and_preserves_errors() {
        let fixture =
            include_str!("../../../docs/design/f5/examples/checkout-two-site-release.json");
        let input: Value = serde_json::from_str(fixture).unwrap();
        let request = json!({"version":1, "operation":"application_plan", "input":input});
        let response: Value = serde_json::from_str(&invoke(&request.to_string()).unwrap()).unwrap();
        assert_eq!(response["result"]["application"], "checkout");
        assert_eq!(response["result"]["stages"].as_array().unwrap().len(), 2);
        assert!(response.get("error").is_none());

        for (request, error) in [
            (
                r#"{"version":2,"operation":"monitor_policy","input":"none"}"#,
                "unsupported_version",
            ),
            (
                r#"{"version":1,"operation":"deploy","input":{}}"#,
                "unknown_operation",
            ),
            ("{", "invalid_request"),
        ] {
            let response: Value = serde_json::from_str(&invoke(request).unwrap()).unwrap();
            assert_eq!(response["error"]["code"], error);
            assert!(response.get("result").is_none());
        }
    }
}

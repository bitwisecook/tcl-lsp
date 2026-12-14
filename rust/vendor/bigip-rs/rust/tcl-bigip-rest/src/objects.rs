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

//! Native mappings for object pull and push operations.

use serde_json::Value;

use crate::{
    api::{Api, ObjectRequest, object_path},
    http::{Method, Response},
    transport::Transport,
};

/// Object kinds with a native resource endpoint.
///
/// The CLI builds both subcommands'
/// `value_parser` from [`OBJECT_KINDS`], and [`kind_to_endpoint`] resolves
/// against these rows. The set used to be written out three times — twice in
/// clap and once in the match plus its error string — and the copies had
/// drifted: clap allowed four kinds while the three monitor and data-group
/// kinds were implemented, endpoint-mapped, and named as supported in an
/// error the user could never reach, because clap rejected the value first
/// (#2073).
///
/// Sorted, so the generated help and the error text list kinds in one order.
pub const OBJECT_KINDS: &[(&str, (&str, &str))] = &[
    ("data-group-internal", ("ltm", "data-group/internal")),
    ("monitor-http", ("ltm", "monitor/http")),
    ("monitor-tcp", ("ltm", "monitor/tcp")),
    ("node", ("ltm", "node")),
    ("pool", ("ltm", "pool")),
    ("rule", ("ltm", "rule")),
    ("virtual", ("ltm", "virtual")),
];

/// The kind names alone, for clap's `value_parser`.
#[must_use]
pub fn object_kind_names() -> Vec<&'static str> {
    OBJECT_KINDS.iter().map(|&(kind, _)| kind).collect()
}

/// Map a `kind` name to its `(module, type)` URI segments, or an error string
/// for an unknown kind.
fn kind_to_endpoint(kind: &str) -> Result<(&'static str, &'static str), String> {
    OBJECT_KINDS
        .iter()
        .find(|&&(name, _)| name == kind)
        .map(|&(_, endpoint)| endpoint)
        .ok_or_else(|| {
            let supported = object_kind_names()
                .iter()
                .map(|kind| format!("'{kind}'"))
                .collect::<Vec<_>>()
                .join(", ");
            format!("unsupported object kind '{kind}' (supported: [{supported}])")
        })
}

fn response_kind(module: &str, object_type: &str) -> String {
    let path = object_type.replace('/', ":");
    let leaf = object_type.rsplit('/').next().unwrap_or(object_type);
    format!("tm:{module}:{path}:{leaf}state")
}

/// GET one object via iControl REST and return its JSON value.
///
/// # Errors
/// Propagates transport / HTTP errors from iControl REST.
pub fn pull_object(
    api: &Api<impl Transport>,
    kind: &str,
    full_path: &str,
) -> Result<Value, String> {
    let (module, otype) = kind_to_endpoint(kind)?;
    let path = object_path(&format!("/mgmt/tm/{module}/{otype}"), full_path);
    api.object(ObjectRequest {
        method: Method::GET,
        path: &path,
        payload: None,
        kind: &response_kind(module, otype),
        full_path: Some(full_path),
        projected: false,
    })
    .map(Response::into_body)
    .map_err(|error| error.to_string())
}

/// PUT (default) or POST (`create`) one object via iControl REST.
///
/// # Errors
/// Returns an error when a replace payload lacks both `fullPath` and `name`,
/// or propagates transport / HTTP errors.
pub fn push_object(
    api: &Api<impl Transport>,
    kind: &str,
    payload: &Value,
    create: bool,
) -> Result<Value, String> {
    let (module, otype) = kind_to_endpoint(kind)?;
    let (method, path) = if create {
        (Method::POST, format!("/mgmt/tm/{module}/{otype}"))
    } else {
        let full_path = payload
            .get("fullPath")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .or_else(|| payload.get("name").and_then(Value::as_str))
            .filter(|s| !s.is_empty());
        let Some(full_path) = full_path else {
            return Err("payload must include fullPath or name".to_owned());
        };
        (
            Method::PUT,
            object_path(&format!("/mgmt/tm/{module}/{otype}"), full_path),
        )
    };
    api.object(ObjectRequest {
        method,
        path: &path,
        payload: Some(payload),
        kind: &response_kind(module, otype),
        full_path: payload.get("fullPath").and_then(Value::as_str),
        projected: false,
    })
    .map(Response::into_body)
    .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::{OBJECT_KINDS, kind_to_endpoint, object_kind_names};

    /// The CLI surface and the endpoint map are one set now. Three kinds used
    /// to be implemented and endpoint-mapped while clap rejected the value
    /// before `kind_to_endpoint` could run (#2073) — and the error the user
    /// could not reach advertised them as supported.
    #[test]
    fn every_offered_kind_resolves_to_an_endpoint() {
        assert_eq!(object_kind_names().len(), OBJECT_KINDS.len());
        for kind in object_kind_names() {
            assert!(
                kind_to_endpoint(kind).is_ok(),
                "`{kind}` is offered on the command line but maps to no endpoint"
            );
        }
        // The three that were unreachable are the point of the fix.
        for kind in ["monitor-http", "monitor-tcp", "data-group-internal"] {
            assert!(object_kind_names().contains(&kind), "{kind} is offered");
        }
    }

    /// Sorted, so clap's `possible values` and the error text agree on order.
    #[test]
    fn the_kind_set_is_sorted_and_its_error_lists_all_of_it() {
        let names = object_kind_names();
        let mut sorted = names.clone();
        sorted.sort_unstable();
        assert_eq!(names, sorted);

        let message = kind_to_endpoint("nonesuch").expect_err("unknown kind errors");
        assert!(message.starts_with("unsupported object kind 'nonesuch'"));
        for kind in names {
            assert!(message.contains(kind), "{message} must name `{kind}`");
        }
    }
}

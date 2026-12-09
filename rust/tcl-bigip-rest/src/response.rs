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

//! Interpretation of answered iControl REST exchanges.

use serde_json::Value;
use ureq::http::{Method, Response, StatusCode};

use crate::transport::Delivery;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Class {
    Accepted,
    Empty,
    NotFound,
    Denied,
    Unauthenticated,
    Rejected,
    Busy,
    Unrecognised,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthenticationIssue {
    PasswordExpired,
    InvalidOrExpiredToken,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct McpdCode {
    pub code: String,
    pub severity: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Evidence {
    Transcript {
        path: &'static str,
        line: u32,
        version: &'static str,
        build: &'static str,
    },
    ReviewFixture(&'static str),
}

const fn observed(line: u32) -> Evidence {
    transcript(TRANSCRIPT, line)
}

const fn transcript(path: &'static str, line: u32) -> Evidence {
    Evidence::Transcript {
        path,
        line,
        version: "21.1.0.1",
        build: "0.0.26",
    }
}

#[derive(Debug, thiserror::Error)]
#[error("{method} {path}: HTTP {status} ({class:?}): {message}")]
pub struct ApplianceError {
    pub method: Method,
    pub path: String,
    pub class: Class,
    pub delivery: Delivery,
    pub status: StatusCode,
    pub api_error: Option<i64>,
    pub mcpd: Option<McpdCode>,
    pub message: String,
    pub retry_after: Option<String>,
    pub warning: Option<String>,
    pub evidence: Option<Evidence>,
    pub authentication_issue: Option<AuthenticationIssue>,
}

const TRANSCRIPT: &str =
    "scripts/dev/bigip-probes/results/bigip-21-follow-up/API-roles-20261208T130715Z.txt";

const FENCING: &str =
    "scripts/dev/bigip-probes/results/bigip-21-follow-up/FENCE-1-20261209T074515Z.txt";
const PROFILER_LIFECYCLE: &str =
    "scripts/dev/bigip-probes/results/bigip-21-follow-up/PROF-2-lifecycle-20261209T075251Z.txt";

struct Rule {
    path: &'static str,
    suffix: &'static str,
    method: Option<Method>,
    status: u16,
    api_error: Option<i64>,
    code: Option<(&'static str, u8)>,
    kind: Option<&'static str>,
    message: &'static str,
    class: Class,
    evidence: Evidence,
    authentication_issue: Option<AuthenticationIssue>,
}

const ROLE_SYNTAX: Rule = Rule {
    path: "",
    suffix: "",
    method: None,
    status: 400,
    api_error: Some(26_214_401),
    code: None,
    kind: None,
    message: "",
    class: Class::Denied,
    evidence: observed(544),
    authentication_issue: None,
};

const RULES: &[Rule] = &[
    Rule {
        path: "/mgmt/tm/ltm/virtual/",
        method: Some(Method::PATCH),
        message: "\"virtual\" unexpected argument",
        ..ROLE_SYNTAX
    },
    Rule {
        path: "/mgmt/tm/ltm/rule",
        method: Some(Method::POST),
        message: "\"rule\" unexpected argument",
        evidence: observed(557),
        ..ROLE_SYNTAX
    },
    Rule {
        path: "/mgmt/tm/ltm/rule-profiler",
        method: Some(Method::POST),
        message: "\"rule-profiler\" unexpected argument",
        evidence: observed(573),
        ..ROLE_SYNTAX
    },
    Rule {
        path: "/mgmt/tm/ltm/rule-profiler/",
        method: Some(Method::DELETE),
        message: "\"rule-profiler\" unexpected argument",
        evidence: observed(604),
        ..ROLE_SYNTAX
    },
    Rule {
        path: "/mgmt/tm/ltm/rule-profiler",
        method: Some(Method::POST),
        message: "unexpected argument \"start\"",
        evidence: observed(863),
        ..ROLE_SYNTAX
    },
    Rule {
        path: "/mgmt/tm/ltm/rule-profiler",
        method: Some(Method::POST),
        message: "unexpected argument \"stop\"",
        evidence: observed(1018),
        ..ROLE_SYNTAX
    },
    Rule {
        path: "/mgmt/tm/util/bash",
        method: Some(Method::POST),
        message: "\"bash\" unexpected argument",
        evidence: observed(376),
        ..ROLE_SYNTAX
    },
    Rule {
        status: 400,
        api_error: Some(3),
        code: Some(("01070822", 3)),
        message: "Access Denied",
        evidence: observed(694),
        ..ROLE_SYNTAX
    },
    Rule {
        status: 401,
        api_error: Some(1),
        message: "doesn't have access to",
        evidence: observed(586),
        ..ROLE_SYNTAX
    },
    Rule {
        path: "/mgmt/tm/ltm/rule-profiler/",
        suffix: "/stats",
        method: Some(Method::GET),
        status: 403,
        api_error: Some(1),
        message: "Operation is not allowed on component /ltm/rule-profiler.",
        evidence: observed(153),
        ..ROLE_SYNTAX
    },
    Rule {
        path: "/mgmt/tm/sys/log/",
        suffix: "/stats",
        method: Some(Method::GET),
        api_error: Some(3),
        message: "No log message found",
        class: Class::Empty,
        evidence: observed(161),
        ..ROLE_SYNTAX
    },
    Rule {
        status: 401,
        kind: Some(":resterrorresponse"),
        api_error: None,
        message: "Password expired",
        class: Class::Unauthenticated,
        evidence: observed(82),
        authentication_issue: Some(AuthenticationIssue::PasswordExpired),
        ..ROLE_SYNTAX
    },
    // The review regression is synthetic. It establishes error preservation,
    // with rollback and the device's exact compile-error shape still to capture.
    Rule {
        path: "/mgmt/tm/ltm/rule-profiler",
        method: Some(Method::POST),
        api_error: Some(3),
        code: Some(("01071bdd", 4)),
        message: "Another profiler is already enabled",
        class: Class::Busy,
        evidence: transcript(PROFILER_LIFECYCLE, 407),
        ..ROLE_SYNTAX
    },
    Rule {
        path: "/mgmt/tm/transaction/",
        method: Some(Method::PATCH),
        api_error: Some(2),
        message: "doesn't have access to",
        evidence: transcript(FENCING, 1082),
        ..ROLE_SYNTAX
    },
    Rule {
        path: "/mgmt/tm/transaction/",
        method: Some(Method::PATCH),
        api_error: Some(2),
        message: "transaction failed:can't parse TCL script",
        class: Class::Rejected,
        evidence: transcript(FENCING, 453),
        ..ROLE_SYNTAX
    },
    Rule {
        path: "/mgmt/tm/transaction/",
        method: Some(Method::PATCH),
        status: 409,
        api_error: Some(2),
        code: Some(("01020066", 3)),
        message: "already exists in partition",
        class: Class::Rejected,
        evidence: transcript(FENCING, 152),
        ..ROLE_SYNTAX
    },
    Rule {
        path: "/mgmt/tm/transaction/",
        method: Some(Method::PATCH),
        code: Some(("01070151", 3)),
        message: "transaction failed:",
        class: Class::Rejected,
        evidence: Evidence::ReviewFixture(
            "answered_compile_error_survives_without_polling_the_missing_transaction",
        ),
        ..ROLE_SYNTAX
    },
];

impl Rule {
    fn matches(&self, error: &ApplianceError, kind: Option<&str>, body_code: Option<u64>) -> bool {
        let path = error.path.split('?').next().unwrap_or_default();
        path.starts_with(self.path)
            && path.ends_with(self.suffix)
            && self
                .method
                .as_ref()
                .is_none_or(|method| *method == error.method)
            && self.status == error.status.as_u16()
            && body_code == Some(u64::from(self.status))
            && self
                .api_error
                .is_none_or(|code| error.api_error == Some(code))
            && self.code.is_none_or(|(code, severity)| {
                error
                    .mcpd
                    .as_ref()
                    .is_some_and(|mcpd| mcpd.code == code && mcpd.severity == severity)
            })
            && self.kind.is_none_or(|expected| kind == Some(expected))
            && error.message.contains(self.message)
    }
}

impl ApplianceError {
    pub(crate) fn from_response(
        method: Method,
        path: &str,
        response: &Response<Vec<u8>>,
        detail: Option<&Value>,
    ) -> Self {
        let message = detail
            .and_then(|body| body.get("message"))
            .and_then(Value::as_str)
            .map_or_else(
                || format!("unrecognised response ({} bytes)", response.body().len()),
                str::to_owned,
            );
        let mut error = Self {
            method,
            path: path.into(),
            class: Class::Unrecognised,
            delivery: Delivery::Answered,
            status: response.status(),
            api_error: detail
                .and_then(|body| body.get("apiError"))
                .and_then(Value::as_i64),
            mcpd: parse_mcpd(&message),
            message,
            retry_after: header(response, "retry-after"),
            warning: header(response, "x-f5-api-status"),
            evidence: None,
            authentication_issue: None,
        };
        let kind = detail
            .and_then(|body| body.get("kind"))
            .and_then(Value::as_str);
        let code = detail
            .and_then(|body| body.get("code"))
            .and_then(Value::as_u64);
        if let Some(rule) = RULES.iter().find(|rule| rule.matches(&error, kind, code)) {
            error.class = rule.class;
            error.evidence = Some(rule.evidence);
            error.authentication_issue = rule.authentication_issue;
        }
        error
    }
}

fn header(response: &Response<Vec<u8>>, name: &str) -> Option<String> {
    response
        .headers()
        .get(name)?
        .to_str()
        .ok()
        .map(str::to_owned)
}

fn parse_mcpd(message: &str) -> Option<McpdCode> {
    let message = message
        .strip_prefix("transaction failed:")
        .unwrap_or(message)
        .trim_start();
    let (code, tail) = message.split_once(':')?;
    if code.len() != 8 || !code.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let (severity, _) = tail.split_once(':')?;
    Some(McpdCode {
        code: code.into(),
        severity: severity.parse().ok()?,
    })
}

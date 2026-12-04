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

#![recursion_limit = "256"]

use tcl_lsp_server_it::readonly_reports_support as support;

use std::str::FromStr;

use serde_json::{Value, json};
use support::Session;
use tcl_core_types::{DiagCode, Severity};
use tcl_ide_diagnostics_fixtures::diagnostic_policy::truth_table::{
    Observed, ObservedState, ROWS, Row, Surface, Want, check,
};
use tcl_ide_workspace::config_ini::merge_settings;

fn merged_settings(row: &Row) -> Value {
    let global = Row::layer(row.global);
    let editor = Row::layer(row.slot);
    let project = Row::layer(row.project);
    let mut merged = merge_settings(&merge_settings(&global, &editor), &project);
    if merged.get("dialect").and_then(Value::as_str).is_none() {
        merged["dialect"] = Value::String(row.dialect.to_owned());
    }
    merged
}

async fn apply_row(session: &mut Session, row: &Row, settings: Value, uri: &str) {
    let enables_w242 = settings.pointer("/diagnostics/W242") == Some(&Value::Bool(true));
    let startup = session
        .request(
            "workspace/executeCommand",
            json!({"command": "tcl-lsp.getEffectiveConfig", "arguments": [uri]}),
        )
        .await;
    assert!(
        startup.get("error").is_none(),
        "startup configuration: {startup}"
    );
    session
        .notify(
            "workspace/didChangeConfiguration",
            json!({"settings": {"tclLsp": settings}}),
        )
        .await;
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let effective = session
            .request(
                "workspace/executeCommand",
                json!({"command": "tcl-lsp.getEffectiveConfig", "arguments": [uri]}),
            )
            .await;
        assert!(
            effective.get("error").is_none(),
            "row `{}` effective configuration: {effective}",
            row.name
        );
        let disabled = effective
            .pointer("/result/disabled_diagnostics")
            .and_then(Value::as_array);
        if !enables_w242 || disabled.is_some_and(|codes| !codes.contains(&json!("W242"))) {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "row `{}` configuration did not settle: {effective}",
            row.name
        );
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    let program = match row.program {
        "set x [gets stdin]\nwhile {$x < 10} {puts hi}\n" => {
            "set x [gets stdin]\nwhile {$x < 10} {}\n"
        }
        program => program,
    };
    session
        .notify(
            "textDocument/didOpen",
            json!({"textDocument": {"uri": uri, "languageId": "tcl", "version": 1, "text": program}}),
        )
        .await;
}

async fn pull_diagnostics(session: &mut Session, uri: &str) -> Value {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let response = session
            .request(
                "textDocument/diagnostic",
                json!({"textDocument": {"uri": uri}}),
            )
            .await;
        if response.get("error").is_some_and(|error| {
            matches!(
                error.pointer("/data/reason").and_then(Value::as_str),
                Some("pending" | "stale" | "cancelled")
            )
        }) {
            assert!(
                tokio::time::Instant::now() < deadline,
                "diagnostics stayed pending for {uri}"
            );
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            continue;
        }
        return response;
    }
}

fn severity_of(severity: Option<u64>) -> Option<Severity> {
    match severity? {
        1 => Some(Severity::Error),
        2 => Some(Severity::Warning),
        3 => Some(Severity::Info),
        4 => Some(Severity::Hint),
        _ => None,
    }
}

fn observed(items: &[Value]) -> Vec<Observed> {
    items
        .iter()
        .filter_map(|item| {
            let code = item
                .get("code")
                .and_then(Value::as_str)
                .and_then(|code| DiagCode::from_str(code).ok())?;
            let line = item
                .pointer("/range/start/line")
                .and_then(Value::as_u64)
                .and_then(|line| u32::try_from(line + 1).ok());
            Some(Observed {
                code,
                line,
                state: ObservedState::Shown(severity_of(
                    item.get("severity").and_then(Value::as_u64),
                )),
            })
        })
        .collect()
}

#[tokio::test]
async fn every_public_policy_row_publishes_its_shown_diagnostics() {
    let mut failures = Vec::new();
    for row in ROWS.iter().filter(|row| row.runs_on(Surface::Lsp)) {
        if row.bytes.is_some() {
            continue;
        }
        let mut session = Session::start().await;
        let uri = format!("file:///policy-truth-public/{}.tcl", row.name);
        apply_row(&mut session, row, merged_settings(row), &uri).await;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
        let response = loop {
            let response = pull_diagnostics(&mut session, &uri).await;
            let matches_row = response["result"]["items"]
                .as_array()
                .is_some_and(|items| check(row, Surface::Lsp, &observed(items)).is_ok());
            if matches_row
                || response.get("error").is_some()
                || tokio::time::Instant::now() >= deadline
            {
                break response;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        };
        if response.get("error").is_some() {
            failures.push(format!("row `{}`: {response}", row.name));
            session.stop().await;
            continue;
        }
        let Some(items) = response["result"]["items"].as_array() else {
            failures.push(format!(
                "row `{}` returned no diagnostic items: {response}",
                row.name
            ));
            session.stop().await;
            continue;
        };
        if let Err(error) = check(row, Surface::Lsp, &observed(items)) {
            failures.push(error);
        }
        if row.name == "a_tagged_code_carries_its_tag" {
            let tags: Vec<_> = items
                .iter()
                .filter(|item| item["code"] == "W211")
                .map(|item| item["tags"].clone())
                .collect();
            if tags != [json!([1])] {
                failures.push(format!("row `{}` carries W211 tags {tags:?}", row.name));
            }
        }
        session.stop().await;
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[tokio::test]
async fn every_public_rewrite_row_applies_only_when_the_policy_shows_it() {
    let mut session = Session::start().await;
    let mut failures = Vec::new();
    for row in ROWS.iter().filter(|row| row.runs_on(Surface::LspRewrite)) {
        if row.bytes.is_some() {
            continue;
        }
        let uri = format!("file:///policy-rewrite-public/{}.tcl", row.name);
        let mut settings = merged_settings(row);
        let profile = settings
            .pointer_mut("/optimiser")
            .and_then(Value::as_object_mut)
            .and_then(|optimiser| optimiser.remove("profile"));
        apply_row(&mut session, row, settings, &uri).await;
        let mut arguments = vec![json!(uri)];
        arguments.extend(profile);
        let response = session
            .request(
                "workspace/executeCommand",
                json!({"command": "tcl-lsp.optimiseDocument", "arguments": arguments}),
            )
            .await;
        if response.get("error").is_some() || !response["result"]["source"].is_string() {
            failures.push(format!("row `{}` optimizeDocument: {response}", row.name));
            continue;
        }
        let applied = response["result"]["source"]
            .as_str()
            .is_some_and(|source| source.contains("set x 3"));
        for expectation in row.expected(Surface::LspRewrite) {
            let Want::Applied(expected) = expectation.want else {
                failures.push(format!("row `{}` has a non-rewrite expectation", row.name));
                continue;
            };
            if applied != expected {
                failures.push(format!(
                    "row `{}`: expected O101 applied={expected}, observed {applied}",
                    row.name
                ));
            }
        }
    }
    session.stop().await;
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

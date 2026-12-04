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

//! `XcDiagnostic` conversion and the `translation_payload` report, through
//! the crate's public entry points.

use f5_xc::{
    DEFAULT_LB_NAME, DEFAULT_NAMESPACE, OutputFormat, XcSeverity, get_xc_diagnostics,
    translate_irule, translation_payload,
};
use serde_json::Value;
use tcl_core_types::{DiagCode, Severity};
use tcl_ide_diagnostics::diagnostic_policy::Finding;
use tcl_model::diagnostic::Producer;

const IRULE: &str = "when HTTP_REQUEST {\n    if { [HTTP::uri] starts_with \"/api\" } {\n        pool api_pool\n    }\n}\n";

fn payload(format: OutputFormat) -> Value {
    install_surfaces();
    translation_payload(
        &translate_irule(IRULE),
        DEFAULT_NAMESPACE,
        DEFAULT_LB_NAME,
        format,
    )
}

#[test]
fn a_diagnostic_converts_to_a_finding_with_its_byte_span() {
    install_surfaces();
    let src = "when HTTP_REQUEST {\n    pool my_pool\n}";
    let diags = get_xc_diagnostics(src);
    let pool = diags
        .iter()
        .find(|d| d.code == DiagCode::Xc100)
        .expect("`pool` is an origin-pool mapping");
    assert_eq!(pool.severity, XcSeverity::Hint);
    assert_eq!(
        &src[pool.span.start() as usize..pool.span.end() as usize],
        "pool my_pool"
    );
    let finding = Finding::from(pool.clone());
    assert_eq!(finding.code, DiagCode::Xc100);
    assert_eq!(finding.span, pool.span);
    assert_eq!(finding.severity, Severity::Hint);
    assert_eq!(finding.producer, Producer::Xc);
    assert!(finding.fixes.is_empty() && finding.data.is_none());
    // An untranslatable event is informational.
    let l4 = get_xc_diagnostics("when CLIENT_ACCEPTED {\n    TCP::collect\n}");
    let event = l4
        .iter()
        .find(|d| d.code == DiagCode::Xc201)
        .expect("an L4 event has no XC equivalent");
    assert_eq!(Finding::from(event.clone()).severity, Severity::Info);
}
#[test]
fn both_carries_terraform_and_json() {
    let out = payload(OutputFormat::Both);
    assert!(
        out["terraform"]
            .as_str()
            .is_some_and(|hcl| hcl.contains("volterra_origin_pool")),
        "{out}"
    );
    assert!(out["json_api"].is_object(), "{out}");
}

#[test]
fn single_format_omits_the_other_rendering() {
    let terraform = payload(OutputFormat::Terraform);
    assert!(terraform.get("terraform").is_some());
    assert!(terraform.get("json_api").is_none(), "{terraform}");

    let api = payload(OutputFormat::Json);
    assert!(api.get("json_api").is_some());
    assert!(api.get("terraform").is_none(), "{api}");
}

#[test]
fn items_are_status_tagged_and_counted() {
    let out = payload(OutputFormat::Both);
    let items = out["items"].as_array().expect("items array");
    assert!(!items.is_empty(), "{out}");
    assert!(
        items
            .iter()
            .all(|i| i.get("status").and_then(Value::as_str).is_some()),
        "{out}"
    );
    let translated = items.iter().filter(|i| i["status"] == "translated").count();
    assert_eq!(Value::from(translated), out["translatable_count"], "{out}");
    assert!(out["coverage_pct"].as_f64().is_some(), "{out}");
}

#[test]
fn console_objects_are_one_pasteable_document_each() {
    let out = payload(OutputFormat::Console);
    let objects = out["console_objects"].as_array().expect("console objects");
    let types: Vec<&str> = objects
        .iter()
        .filter_map(|o| o["object_type"].as_str())
        .collect();
    assert!(types.contains(&"origin_pool"), "{out}");
    assert!(types.contains(&"http_loadbalancer"), "{out}");

    for object in objects {
        let document = object["document"].as_object().expect("document");
        // A create takes `{metadata, spec}` and nothing else, so anything
        // extra here is something the Console editor would reject.
        let mut keys: Vec<&str> = document.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, ["metadata", "spec"], "{object}");

        let metadata = document["metadata"].as_object().expect("metadata");
        let mut meta_keys: Vec<&str> = metadata.keys().map(String::as_str).collect();
        meta_keys.sort_unstable();
        assert_eq!(
            meta_keys,
            [
                "annotations",
                "description",
                "disable",
                "labels",
                "name",
                "namespace"
            ],
            "{object}"
        );
        assert_eq!(metadata["namespace"], Value::from(DEFAULT_NAMESPACE));
        assert_eq!(metadata["name"], object["name"]);
    }
}

#[test]
fn console_document_names_are_valid_xc_names() {
    install_surfaces();
    // A partition-qualified pool is the ordinary BIG-IP spelling, and
    // `/` is not legal in a DNS-1035 name, so a document carrying the
    // raw path would be rejected on paste.
    let result = translate_irule("when HTTP_REQUEST {\n  pool /Common/web-pool\n}\n");
    let out = translation_payload(
        &result,
        DEFAULT_NAMESPACE,
        DEFAULT_LB_NAME,
        OutputFormat::Console,
    );
    for object in out["console_objects"].as_array().expect("objects") {
        let name = object["document"]["metadata"]["name"]
            .as_str()
            .expect("metadata name");
        assert!(
            name.starts_with(|c: char| c.is_ascii_lowercase())
                && name
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
                && !name.ends_with('-')
                && name.len() <= 63,
            "not a DNS-1035 name: {name:?}"
        );
    }

    // The pool keeps its partition, and its source path is recoverable.
    let pool = out["console_objects"]
        .as_array()
        .expect("objects")
        .iter()
        .find(|o| o["object_type"] == "origin_pool")
        .expect("origin pool");
    assert!(
        pool["document"]["metadata"]["name"]
            .as_str()
            .is_some_and(|n| n.starts_with("common-web-pool-")),
        "{pool}"
    );
    assert_eq!(pool["source_path"], Value::from("/Common/web-pool"));
    assert_eq!(
        pool["document"]["metadata"]["description"],
        Value::from("Translated from BIG-IP /Common/web-pool")
    );
}

#[test]
fn console_format_carries_neither_other_rendering() {
    let out = payload(OutputFormat::Console);
    assert!(out.get("terraform").is_none(), "{out}");
    assert!(out.get("json_api").is_none(), "{out}");
    // The coverage report travels with every format.
    assert!(out["coverage_pct"].as_f64().is_some(), "{out}");
}

#[test]
fn both_stays_terraform_and_json_only() {
    // A client that asked for everything before the Console rendering
    // existed must not start receiving it.
    let out = payload(OutputFormat::Both);
    assert!(out.get("console_objects").is_none(), "{out}");
}

/// Installs the shipped command surfaces; every test calls it before its
/// first registry read.
fn install_surfaces() {
    tcl_catalogue::install().expect("the shipped surface set installs");
}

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

//! VS Code answers `workspace/configuration` with every default in its
//! `package.json`, and the server cannot tell those echoes from a user's choice
//! (config-precedence.md). So each default must be what the server already does
//! when nothing is sent, or a file behaves differently in VS Code than under the
//! CLI or an editor that sends nothing. This applies the whole default payload
//! and checks that `getEffectiveConfig` does not move.

use serde_json::{Map, Value};

const PACKAGE_JSON: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../editors/vscode/package.json"
);

/// The `tclLsp` object VS Code's `getConfiguration("tclLsp")` returns when no
/// setting is set, after the client middleware's own edits.
fn vscode_default_payload() -> Value {
    let text = std::fs::read_to_string(PACKAGE_JSON).expect("reading package.json");
    let manifest: Value = serde_json::from_str(&text).expect("parsing package.json");
    let groups = manifest["contributes"]["configuration"]
        .as_array()
        .expect("contributes.configuration");
    let mut root = Map::new();
    for group in groups {
        let properties = group["properties"].as_object().expect("properties");
        for (name, schema) in properties {
            let Some(path) = name.strip_prefix("tclLsp.") else {
                continue;
            };
            let default = schema.get("default").cloned().unwrap_or(Value::Null);
            let mut parts: Vec<&str> = path.split('.').collect();
            let leaf = parts.pop().expect("a key");
            let mut node = &mut root;
            for part in parts {
                node = node
                    .entry(part)
                    .or_insert_with(|| Value::Object(Map::new()))
                    .as_object_mut()
                    .unwrap_or_else(|| panic!("{name} nests under a leaf"));
            }
            node.insert(leaf.to_owned(), default);
        }
    }
    // `clientCore.ts` drops these three: each default means "unset", and the
    // server reads the literal value as a choice.
    if let Some(diagnostics) = root.get_mut("diagnostics").and_then(Value::as_object_mut) {
        diagnostics.remove("genericVariablePatterns");
        diagnostics.remove("exclude");
    }
    if let Some(signature) = root.get_mut("signatureHelp").and_then(Value::as_object_mut) {
        signature.remove("disabledCommands");
    }
    // The middleware also resolves each `null` feature toggle; the server
    // ignores a `null`, and the extension's own suite holds what it resolves
    // to against the server's feature defaults.
    Value::Object(root)
}

async fn effective_config(backend: &crate::Backend) -> Value {
    backend
        .get_effective_config_command(&[serde_json::json!("file:///parity.irul")])
        .await
        .expect("effective config")
        .expect("config payload")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn vscode_package_defaults_change_nothing_the_server_reports() {
    // The real constructor, so a default set there is what is compared.
    let (service, _socket) = tower_lsp_server::LspService::new(crate::Backend::new);
    let backend = service.inner();
    let mut before = effective_config(backend).await;
    backend.apply_global_config(&vscode_default_payload()).await;
    let mut after = effective_config(backend).await;

    // The one deliberate echo exception: a configured `tclLsp.dialect` counts as
    // explicit even when it equals the default (dialect-detection.md). The
    // dialect itself must still agree.
    for report in [&mut before, &mut after] {
        report
            .as_object_mut()
            .expect("an object")
            .remove("dialect_explicitly_set");
    }

    let (before, after) = (before.as_object().unwrap(), after.as_object().unwrap());
    let moved: Vec<String> = before
        .iter()
        .filter(|(key, value)| after.get(*key) != Some(*value))
        .map(|(key, value)| format!("{key}: server {value} → VS Code {}", after[key]))
        .collect();
    assert!(
        moved.is_empty(),
        "package.json defaults differ from the server's:\n{}",
        moved.join("\n")
    );
}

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

//! Error translation through the workspace command's response API.

use tcl_lsp_commands::source_transforms::unminify_error;

#[test]
fn unminify_error_command_echoes_original_and_flags_change() {
    // No argument → None.
    assert!(unminify_error(&[]).is_none());
    let out = unminify_error(&[serde_json::json!("oops at a")]).expect("some");
    assert_eq!(
        out.get("originalError").and_then(serde_json::Value::as_str),
        Some("oops at a"),
    );
    assert!(
        out.get("translatedError")
            .and_then(serde_json::Value::as_str)
            .is_some()
    );
    assert!(
        out.get("changed")
            .and_then(serde_json::Value::as_bool)
            .is_some()
    );
}
#[test]
fn unminify_error_command_translates_names() {
    let args = vec![
        serde_json::Value::String("can't read \"a\": no such variable".to_owned()),
        serde_json::Value::String("# Procs\n  a <- greet".to_owned()),
    ];
    let result = unminify_error(&args).expect("some");
    assert_eq!(
        result["translatedError"],
        serde_json::json!("can't read \"greet\": no such variable")
    );
    assert_eq!(result["changed"], serde_json::json!(true));
}

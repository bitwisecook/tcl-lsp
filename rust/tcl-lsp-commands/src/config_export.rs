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

//! Configuration export for the editor command.

use std::fmt::Write as _;

use serde_json::{Map, Value};

/// Render the effective settings in the layout read by `config.ini`.
#[must_use]
pub fn render_config_ini(
    features: &Map<String, Value>,
    optimiser_enabled: bool,
    line_length: u32,
    disabled: &[String],
    exclude: &[String],
) -> String {
    let mut out = String::from("# tcl-lsp configuration (exported)\n\n[features]\n");
    let mut feature_keys: Vec<_> = features.keys().collect();
    feature_keys.sort();
    for key in feature_keys {
        let enabled = features.get(key).and_then(Value::as_bool) == Some(true);
        let _ = writeln!(out, "{key} = {enabled}");
    }
    let _ = write!(out, "\n[optimiser]\nenabled = {optimiser_enabled}\n");
    let _ = write!(out, "\n[style]\nlineLength = {line_length}\n");
    if !disabled.is_empty() || !exclude.is_empty() {
        out.push_str("\n[diagnostics]\n");
        for code in disabled {
            let _ = writeln!(out, "{code} = false");
        }
        // Continuation lines preserve brace alternations that contain commas.
        if !exclude.is_empty() {
            out.push_str("exclude =\n");
            for pattern in exclude {
                let _ = writeln!(out, "    {pattern}");
            }
        }
    }
    out
}

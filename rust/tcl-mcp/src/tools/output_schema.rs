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

//! The result contract of the diagnostics tools, shared by their text and
//! structured results.

// registry-axis-ok(file): irreducible — MCP tool names, not Tcl words; until never

use serde_json::{Map, Value, json};

pub fn has_structured_diagnostics(tool: &str) -> bool {
    matches!(tool, "analyze" | "validate" | "review" | "find-legacy")
}

/// The wire contract shared by the text and structured diagnostics results.
pub fn diagnostic_output_schema(tool: &str) -> Option<Map<String, Value>> {
    if !has_structured_diagnostics(tool) {
        return None;
    }
    let string = json!({ "type": "string" });
    let count = json!({ "type": "integer", "minimum": 0 });
    let list = |of: &str| json!({ "type": "array", "items": { "$ref": format!("#/$defs/{of}") } });
    let diagnostic_list = list("diagnostic");
    let mut properties = match tool {
        "analyze" => json!({
            "diagnostic_count": count, "diagnostics": diagnostic_list,
            "symbols": list("symbol"), "events": list("event"), "event_order": list("orderedEvent")
        }),
        "validate" => json!({
            "total": count,
            "categories": {
                "type": "object",
                "additionalProperties": {
                    "type": "object", "required": ["label", "items"],
                    "properties": { "label": string, "items": diagnostic_list }
                }
            }
        }),
        "review" => json!({
            "total": count, "security": diagnostic_list, "taint": diagnostic_list,
            "thread_safety": diagnostic_list
        }),
        "find-legacy" => json!({
            "total": count, "patterns": list("legacyDiagnostic")
        }),
        _ => unreachable!("diagnostics schema catalogue"),
    };
    properties["suppressed"] = list("suppressed");
    properties["analysis_context_unavailable"] = json!({
        "anyOf": [{ "$ref": "#/$defs/contextUnavailable" }, { "type": "null" }]
    });
    let required: Vec<_> = properties.as_object()?.keys().collect();
    let schema = json!({
        "type": "object",
        "required": required,
        "properties": properties,
        "$defs": {
            "contextUnavailable": { "type": "object", "required": ["kind"],
                "properties": { "kind": string } },
            "Position": { "type": "object", "required": ["line", "character"],
                "properties": { "line": count, "character": count } },
            "Range": { "type": "object", "required": ["start", "end"],
                "properties": { "start": {"$ref": "#/$defs/Position"}, "end": {"$ref": "#/$defs/Position"} } },
            "fix": { "type": "object", "required": ["range", "new_text", "description"],
                "properties": { "range": {"$ref": "#/$defs/Range"}, "new_text": string, "description": string } },
            "diagnostic": { "type": "object", "required": ["code", "severity", "message", "range", "category"],
                "properties": { "code": string, "severity": string, "message": string,
                    "range": {"$ref": "#/$defs/Range"}, "category": string, "fixes": list("fix") } },
            "legacyDiagnostic": { "allOf": [
                {"$ref": "#/$defs/diagnostic"},
                {"type": "object", "required": ["conversion"], "properties": {"conversion": string}}
            ] },
            "suppressed": { "type": "object", "required": ["range", "reason", "message"],
                "oneOf": [{ "required": ["code"] }, { "required": ["producer", "codes"] }],
                "properties": { "code": string, "reason": string, "producer": string,
                    "codes": { "type": "array", "items": string },
                    "range": { "anyOf": [{"$ref": "#/$defs/Range"}, {"type": "null"}] },
                    "message": { "type": ["string", "null"] } } },
            "symbol": { "type": "object", "required": ["name", "kind", "range", "selection_range", "children"],
                "properties": { "name": string, "kind": string, "detail": string,
                    "range": {"$ref": "#/$defs/Range"}, "selection_range": {"$ref": "#/$defs/Range"},
                    "children": list("symbol") } },
            "event": { "type": "object", "required": ["name", "line"],
                "properties": { "name": string, "line": count } },
            "orderedEvent": { "type": "object", "required": ["index", "name", "multiplicity"],
                "properties": { "index": count, "name": string, "multiplicity": string } }
        }
    });
    schema.as_object().cloned()
}

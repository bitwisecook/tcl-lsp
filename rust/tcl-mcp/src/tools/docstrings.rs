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

//! The docstring tools: generate one, read a procedure's documentation and update a file's docstrings.

use super::{analyse, analysis_source, arg_bool, arg_str, refused, resolve_dialect};
use serde_json::{Map, Value, json};
use tcl_lexer::LineIndex;

/// Split the original text at the line ends recognised by analysis.
fn split_keep_ends(original: &str, analysis_text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut start = 0;
    for (i, &b) in analysis_text.as_bytes().iter().enumerate() {
        if b == b'\n' {
            out.push(original[start..=i].to_owned());
            start = i + 1;
        }
    }
    if start < original.len() {
        out.push(original[start..].to_owned());
    }
    out
}

// ── Docstring tools ───────────────────────────────────────────────────

pub(super) fn generate_docstring(args: &Value) -> Value {
    let source = &analysis_source(args);
    let dialect = resolve_dialect(args, source);
    let proc_name = arg_str(args, "proc_name");
    let style = match arg_str(args, "style") {
        "" => "doxygen",
        s => s,
    };
    let decoration = arg_bool(args, "decoration");
    let analysis = analyse(source, &dialect);
    let Some(declarations) =
        tcl_ide_names::procedure_symbol::for_literal_name(source, &analysis, proc_name)
    else {
        return refused("The current original procedure inventory is unavailable");
    };
    match declarations.as_slice() {
        [proc] => {
            let tag = tcl_ide_format::formatting::resolve_tag_style(style);
            let docstring = tcl_ide_format::formatting::generate_stub_for_proc(
                proc, tag, decoration, '.', 70, "",
            );
            json!({ "proc": proc_name, "docstring": docstring })
        }
        [] => refused(format_args!(
            "Proc '{proc_name}' not found at global scope; use its qualified name for a namespace declaration"
        )),
        _ => {
            let mut result = refused(format_args!(
                "Proc '{proc_name}' has multiple source declarations"
            ));
            result["declarations"] = json!(
                declarations
                    .iter()
                    .map(|proc| json!({
                        "name_start": proc.name_span.start(),
                        "name_end": proc.name_span.end(),
                    }))
                    .collect::<Vec<_>>()
            );
            result
        }
    }
}

pub(super) fn read_proc_docs(args: &Value) -> Value {
    let source = &analysis_source(args);
    let dialect = resolve_dialect(args, source);
    let analysis = analyse(source, &dialect);
    let Some(procs) = tcl_ide_names::procedure_symbol::declarations(source, &analysis) else {
        return refused("The current original procedure inventory is unavailable");
    };
    let entries: Vec<Value> = procs
        .into_iter()
        .map(|proc| {
            let params: Vec<Value> = proc
                .params
                .iter()
                .map(|p| {
                    if p.has_default {
                        json!({ "name": p.name, "default": p.default_value })
                    } else {
                        json!({ "name": p.name })
                    }
                })
                .collect();
            let mut entry =
                json!({ "name": proc.name, "qualified_name": proc.qualified_name, "params": params });
            let m = entry.as_object_mut().expect("json object");
            if let Some(original) = analysis
                .original_procedure_declarations()
                .find(|row| row.metadata().name_span == proc.name_span)
            {
                m.insert(
                    "name_source".to_owned(),
                    json!(arg_str(args, "source").get(original.name_input().span().as_range())),
                );
            }
            m.insert("name_start".to_owned(), json!(proc.name_span.start()));
            m.insert("name_end".to_owned(), json!(proc.name_span.end()));
            if proc.doc.is_empty() {
                m.insert("doc".to_owned(), Value::Null);
            } else {
                m.insert("doc_raw".to_owned(), json!(proc.doc));
                m.insert(
                    "doc".to_owned(),
                    tcl_ide_format::formatting::parse_docstring(&proc.doc).to_json(),
                );
            }
            if !proc.param_traits.is_empty() {
                let mut traits = Map::new();
                for (name, set) in &proc.param_traits {
                    let mut names: Vec<&str> = set.iter().map(|t| t.as_str()).collect();
                    names.sort_unstable();
                    traits.insert(name.clone(), json!(names));
                }
                m.insert("param_traits".to_owned(), Value::Object(traits));
            }
            entry
        })
        .collect();
    json!({ "procs": entries })
}

pub(super) fn update_docstrings(args: &Value) -> Value {
    let source = &analysis_source(args);
    let dialect = resolve_dialect(args, source);
    let style = match arg_str(args, "style") {
        "" => "doxygen",
        s => s,
    };
    let decoration = arg_bool(args, "decoration");
    let analysis = analyse(source, &dialect);
    let line_index = LineIndex::new(source);
    let tag = tcl_ide_format::formatting::resolve_tag_style(style);
    let Some(procs) = tcl_ide_names::procedure_symbol::declarations(source, &analysis) else {
        return refused("The current original procedure inventory is unavailable");
    };
    let total_procs = procs.len();

    // Insert from the last original declaration so earlier source positions
    // stay valid while each independent declaration receives its own comment.
    let mut targets: Vec<_> = procs
        .into_iter()
        .filter(|proc| proc.doc.is_empty())
        .collect();
    targets.sort_by_key(|p| std::cmp::Reverse(line_index.line_at(p.name_span.start())));

    let mut lines: Vec<String> = split_keep_ends(arg_str(args, "source"), source);
    for proc in &targets {
        let stub =
            tcl_ide_format::formatting::generate_stub_for_proc(proc, tag, decoration, '.', 70, "");
        let at = (line_index.line_at(proc.name_span.start()) as usize).min(lines.len());
        lines.insert(at, format!("{stub}\n"));
    }
    json!({
        "source": lines.concat(),
        "procs_documented": targets.len(),
        "total_procs": total_procs,
    })
}

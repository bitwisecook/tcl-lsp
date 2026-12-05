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

//! Readonly source declaration graphs. Node IDs distinguish inventory entries;
//! they grant no command publication, body execution or editable name geometry.

use serde_json::{Value, json};
use tcl_binding::command_binding::ir::Module;
use tcl_binding::declarations::ProcDef;
use tcl_binding::signature_scan::original_name::SourceDeclarationMetadata;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_model::source_declaration::OriginalDeclarationIdentity;
use tcl_ide_names::declarations::invocation_targets_declaration;

const GRAPH_URI: &str = "<analysis-graph>";

pub(super) fn procedure_view(
    source: &str,
    analysis: &AnalysisResult,
    compilation: Option<(
        &Module,
        &tcl_compiler::interprocedural::InterproceduralAnalysis,
    )>,
) -> Option<Value> {
    if analysis.allows_lexical_declaration_advice() {
        return None;
    }
    OriginalDeclarationIdentity::for_document(GRAPH_URI, source, analysis)?;
    let declarations = analysis
        .original_procedure_declarations()
        .collect::<Vec<_>>();
    let identities = declarations
        .iter()
        .map(|row| OriginalDeclarationIdentity::for_procedure(GRAPH_URI, source, analysis, row))
        .collect::<Option<Vec<_>>>()?;
    let index = tcl_lexer::LineIndex::new(source);
    let labels = declarations
        .iter()
        .zip(&identities)
        .map(|(row, identity)| {
            row.name()
                .source_spelling()
                .unwrap_or_else(|| identity.label())
        })
        .collect::<Vec<_>>();
    let mut nodes = Vec::new();
    let mut references = Vec::new();
    for (ordinal, (row, identity)) in declarations.iter().zip(&identities).enumerate() {
        let proc = row.metadata();
        let body_id =
            compilation.and_then(|(module, _)| compiled_body_id(source, analysis, module, row));
        let summary = compilation
            .and_then(|(_, interproc)| body_id.and_then(|id| interproc.procedures.get(&id)));
        nodes.push(json!({
            "id": format!("declaration-{ordinal}"),
            "bodyId": body_id.map(tcl_core_types::ProcedureId::ordinal),
            "bodyKey": body_id.map(tcl_core_types::ProcedureId::reporting_key),
            "name": labels[ordinal],
            "params": proc.params.iter().map(|param| &param.name).collect::<Vec<_>>(),
            "line": super::line0(&index, identity.span().start()),
            "span": {"start": identity.span().start(), "end": identity.span().end()},
            "pure": summary.map(|summary| summary.pure),
            "effects": summary.map(|summary| super::effect_region_str(summary.effect_reads | summary.effect_writes)),
        }));
        let mut sites = analysis
            .command_invocations
            .iter()
            .filter(|invocation| {
                invocation_targets_declaration(source, analysis, invocation, row, true)
            })
            .map(|invocation| invocation.range)
            .collect::<Vec<_>>();
        sites.sort_unstable_by_key(|span| (span.start(), span.end()));
        sites.dedup();
        references.push(json!({ "id": format!("declaration-{ordinal}"), "name": labels[ordinal],
            "sites": sites.iter().map(|span| super::pos_value(&index, source, span.start())).collect::<Vec<_>>() }));
    }
    let mut edges = Vec::<Value>::new();
    let mut incoming = vec![false; declarations.len()];
    let mut outgoing = vec![false; declarations.len()];
    for (callee, declaration) in declarations.iter().enumerate() {
        for invocation in &analysis.command_invocations {
            if !invocation.lookup.is_execution_site()
                || !invocation_targets_declaration(source, analysis, invocation, declaration, true)
            {
                continue;
            }
            let Some(caller) = caller(source, analysis, &declarations, invocation.range) else {
                continue;
            };
            let caller = caller.declaration();
            let caller_id = caller.map_or_else(
                || super::TOP_LEVEL.to_owned(),
                |ordinal| format!("declaration-{ordinal}"),
            );
            let target_id = format!("declaration-{callee}");
            let position = super::pos_value(&index, source, invocation.range.start());
            if let Some(edge) = edges
                .iter_mut()
                .find(|edge| edge["caller_id"] == caller_id && edge["callee_id"] == target_id)
            {
                let sites = edge["call_sites"].as_array_mut()?;
                if !sites.contains(&position) {
                    sites.push(position);
                }
            } else {
                edges.push(json!({"caller_id": caller_id, "callee_id": target_id,
                    "caller": caller.map_or(super::TOP_LEVEL, |ordinal| labels[ordinal].as_str()),
                    "callee": labels[callee], "call_sites": [position]}));
            }
            incoming[callee] = true;
            if let Some(caller) = caller {
                outgoing[caller] = true;
            }
        }
    }
    let (root_ids, leaf_ids, roots, leaves) = graph_endpoints(&labels, &incoming, &outgoing);
    let mut graph = json!({"projection": "original-source-declarations", "nodes": nodes, "edges": edges,
        "references": references, "roots": roots, "leaf_procs": leaves,
        "root_ids": root_ids, "leaf_ids": leaf_ids});
    append_hosted_procedures(source, analysis, &mut graph)?;
    Some(graph)
}

type GraphEndpoints = (Vec<String>, Vec<String>, Vec<String>, Vec<String>);

fn graph_endpoints(labels: &[String], incoming: &[bool], outgoing: &[bool]) -> GraphEndpoints {
    let root_ids = incoming
        .iter()
        .enumerate()
        .filter(|(_, called)| !**called)
        .map(|(ordinal, _)| format!("declaration-{ordinal}"))
        .collect::<Vec<_>>();
    let leaf_ids = outgoing
        .iter()
        .enumerate()
        .filter(|(_, calls)| !**calls)
        .map(|(ordinal, _)| format!("declaration-{ordinal}"))
        .collect::<Vec<_>>();
    let roots = labels
        .iter()
        .enumerate()
        .filter(|(ordinal, _)| !incoming[*ordinal])
        .map(|(_, label)| label.clone())
        .collect::<Vec<_>>();
    let leaves = labels
        .iter()
        .enumerate()
        .filter(|(ordinal, _)| !outgoing[*ordinal])
        .map(|(_, label)| label.clone())
        .collect::<Vec<_>>();
    (root_ids, leaf_ids, roots, leaves)
}

/// Hosted headers remain source cards without borrowing C/Jim publication or
/// compiled body identity. Unsupported names retain their original span and ID.
fn append_hosted_procedures(
    source: &str,
    analysis: &AnalysisResult,
    graph: &mut Value,
) -> Option<()> {
    let config = analysis.body_lexer_config?;
    let image = tcl_lexer::SourceImage::document(source);
    let index = tcl_lexer::LineIndex::new(source);
    for (ordinal, row) in analysis
        .original_vendor_procedure_declarations()
        .enumerate()
    {
        let input = row.name_input();
        if !input.matches_source(&image, config) {
            return None;
        }
        let id = format!("hosted-declaration-{ordinal}");
        let name = input
            .literal_units(row.purpose())
            .and_then(|units| std::str::from_utf8(units).ok())
            .map_or_else(|| id.clone(), str::to_owned);
        let span = input.span();
        graph["nodes"].as_array_mut()?.push(json!({
            "id": id, "name": name,
            "projection": "hosted-source-declaration",
            "params": row.metadata().params.iter().map(|param| &param.name).collect::<Vec<_>>(),
            "line": super::line0(&index, span.start()),
            "span": {"start": span.start(), "end": span.end()},
            "pure": null, "effects": null,
        }));
        graph["references"]
            .as_array_mut()?
            .push(json!({"id": id, "name": name, "sites": []}));
        for key in ["roots", "leaf_procs"] {
            graph[key].as_array_mut()?.push(json!(name));
        }
        for key in ["root_ids", "leaf_ids"] {
            graph[key].as_array_mut()?.push(json!(id));
        }
    }
    Some(())
}

/// Original declarations with no independently matched compiled body. These
/// cards preserve authored functions while withholding every execution summary.
pub(super) fn uncompiled_procedure_nodes(
    source: &str,
    analysis: &AnalysisResult,
    module: &Module,
) -> Vec<Value> {
    let Some(graph) = procedure_view(source, analysis, None) else {
        return Vec::new();
    };
    let represented = analysis
        .original_procedure_declarations()
        .enumerate()
        .filter(|(_, row)| compiled_label(source, analysis, module, row).is_some())
        .map(|(ordinal, _)| format!("declaration-{ordinal}"))
        .collect::<std::collections::HashSet<_>>();
    graph["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|node| {
            node["id"]
                .as_str()
                .is_some_and(|id| !represented.contains(id))
        })
        .cloned()
        .collect()
}

/// Select the body retained for this exact source declaration and allocation.
pub(super) fn compiled_body_id(
    source: &str,
    analysis: &AnalysisResult,
    module: &Module,
    declaration: &SourceDeclarationMetadata<ProcDef>,
) -> Option<tcl_binding::command_binding::ir::ProcedureId> {
    tcl_compiler::source_graph::procedure_body_for_declaration(
        source,
        analysis,
        module,
        declaration,
    )
    .map(|(id, _)| id)
}

/// Presentation label of an independently selected source body.
pub(super) fn compiled_label<'a>(
    source: &str,
    analysis: &AnalysisResult,
    module: &'a Module,
    declaration: &SourceDeclarationMetadata<ProcDef>,
) -> Option<&'a str> {
    tcl_compiler::source_graph::procedure_body_for_declaration(
        source,
        analysis,
        module,
        declaration,
    )
    .map(|(_, procedure)| procedure.qualified_name.as_str())
}

#[derive(Clone, Copy)]
enum SourceCaller {
    TopLevel,
    Procedure(usize),
}
impl SourceCaller {
    fn declaration(self) -> Option<usize> {
        match self {
            Self::TopLevel => None,
            Self::Procedure(ordinal) => Some(ordinal),
        }
    }
}

/// Source containment groups calls under a genuine braced original body word.
/// This grouping supplies no procedure activation or runtime caller frame.
fn caller(
    source: &str,
    analysis: &AnalysisResult,
    declarations: &[&SourceDeclarationMetadata<ProcDef>],
    range: tcl_lexer::Span,
) -> Option<SourceCaller> {
    let image = tcl_lexer::SourceImage::document(source);
    let config = analysis.body_lexer_config?;
    let realm = analysis.retained_command_realm()?;
    let mut owners = Vec::new();
    for (ordinal, declaration) in declarations.iter().enumerate() {
        let proc = declaration.metadata();
        if !(proc.body_span.start() <= range.start() && range.end() <= proc.body_span.end()) {
            continue;
        }
        let input =
            realm.original_written_name_input_at_span_in_source(&image, proc.body_span, config)?;
        let word = input.original_word_key()?.original_word();
        if word.group().kind != tcl_lexer::WordKind::Braced {
            return None;
        }
        let content = word.content_span().ok()?;
        if content.start() <= range.start() && range.end() <= content.end() {
            owners.push((ordinal, content));
        }
    }
    owners.sort_by_key(|(_, span)| span.len());
    match owners.as_slice() {
        [] => Some(SourceCaller::TopLevel),
        [(ordinal, _)] => Some(SourceCaller::Procedure(*ordinal)),
        [(ordinal, first), (_, second), ..] if first.len() < second.len() => {
            Some(SourceCaller::Procedure(*ordinal))
        }
        _ => None,
    }
}

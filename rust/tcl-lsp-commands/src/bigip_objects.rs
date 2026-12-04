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

//! Graph and rewrite computations over BIG-IP configurations.

use std::collections::{HashMap, HashSet};
use std::hash::BuildHasher;

/// One object as the clients model it, at the depth it was reached.
///
/// `sourceOrigin` is always null: the clients read the field, but the
/// graph does not track how a stanza reached the file, and inventing a
/// value would be worse than saying nothing.
fn linked_object_node(
    node: &tcl_bigip::graph::ObjectNode,
    depth: u64,
    source: &str,
    index: &tcl_lexer::LineIndex,
) -> Option<serde_json::Value> {
    let start = index.position_at_utf16(u32::try_from(node.header_start_offset).ok()?, source);
    let end = index.position_at_utf16(u32::try_from(node.end_offset).ok()?, source);
    Some(serde_json::json!({
        "id": node.node_id,
        "uri": node.uri,
        "module": node.module,
        "objectType": node.object_type,
        "identifier": node.identifier,
        "kind": node.kind,
        "header": node.header,
        "depth": depth,
        "sourceOrigin": serde_json::Value::Null,
        "range": {
            "start": { "line": start.line, "character": start.character.get() },
            "end": { "line": end.line, "character": end.character.get() },
        },
    }))
}

/// Breadth-first from every root, out to `max_depth` hops and at most
/// `max_nodes` objects.
///
/// Returns the nodes in the order they were reached and the depth each was
/// first reached at. Stopping the walk on `max_nodes`, rather than
/// truncating afterwards, is what lets the caller emit only edges whose
/// both ends are present.
fn walk_linked_objects<'a>(
    root_ids: &[&'a str],
    outgoing: &HashMap<&'a str, Vec<&'a tcl_bigip::graph::ObjectEdge>>,
    by_id: &HashMap<&'a str, &'a tcl_bigip::graph::ObjectNode>,
    max_depth: u64,
    max_nodes: usize,
) -> (Vec<&'a str>, HashMap<&'a str, u64>) {
    use std::collections::VecDeque;

    let mut depth_of: HashMap<&str, u64> = HashMap::new();
    let mut order: Vec<&str> = Vec::new();
    let mut queue: VecDeque<(&str, u64)> = VecDeque::new();
    for id in root_ids {
        if depth_of.contains_key(id) {
            continue;
        }
        depth_of.insert(id, 0);
        order.push(id);
        queue.push_back((id, 0));
    }
    while let Some((id, depth)) = queue.pop_front() {
        if depth >= max_depth || order.len() >= max_nodes {
            continue;
        }
        for edge in outgoing.get(id).into_iter().flatten() {
            let target = edge.target_id.as_str();
            if depth_of.contains_key(target) || !by_id.contains_key(target) {
                continue;
            }
            if order.len() >= max_nodes {
                break;
            }
            depth_of.insert(target, depth + 1);
            order.push(target);
            queue.push_back((target, depth + 1));
        }
    }
    (order, depth_of)
}

/// The graph walk behind `tcl-lsp.extractLinkedObjects`.
#[must_use]
pub fn linked_objects_payload(
    sources: &[(String, String)],
    cursors: &[(String, usize)],
    max_depth: u64,
    max_nodes: usize,
) -> Option<serde_json::Value> {
    let graph = build_graph(sources);

    let nodes: Vec<&tcl_bigip::graph::ObjectNode> = graph
        .nodes_by_uri
        .iter()
        .flat_map(|(_uri, ns)| ns.iter())
        .collect();

    // The stanza a cursor sits in. The innermost match wins, so a cursor
    // inside a nested block still names the object that contains it.
    let root_ids: Vec<&str> = cursors
        .iter()
        .filter_map(|(uri, offset)| {
            nodes
                .iter()
                .filter(|n| {
                    &n.uri == uri && *offset >= n.header_start_offset && *offset < n.end_offset
                })
                .min_by_key(|n| n.end_offset - n.header_start_offset)
                .map(|n| n.node_id.as_str())
        })
        .collect();
    let first_root = *root_ids.first()?;

    let mut outgoing: HashMap<&str, Vec<&tcl_bigip::graph::ObjectEdge>> = HashMap::new();
    for edge in &graph.edges {
        outgoing
            .entry(edge.source_id.as_str())
            .or_default()
            .push(edge);
    }
    let by_id: HashMap<&str, &tcl_bigip::graph::ObjectNode> =
        nodes.iter().map(|n| (n.node_id.as_str(), *n)).collect();

    let (order, depth_of) = walk_linked_objects(&root_ids, &outgoing, &by_id, max_depth, max_nodes);

    let source_indices: HashMap<_, _> = sources
        .iter()
        .map(|(uri, text)| {
            (
                uri.as_str(),
                (text.as_str(), tcl_lexer::LineIndex::new_lsp(text)),
            )
        })
        .collect();
    let node_values: Vec<serde_json::Value> = order
        .iter()
        .map(|id| {
            let node = by_id.get(id)?;
            let (source, index) = source_indices.get(node.uri.as_str())?;
            linked_object_node(node, depth_of.get(id).copied().unwrap_or(0), source, index)
        })
        .collect::<Option<_>>()?;

    let edge_values = linked_object_edges(&graph.edges, &depth_of);

    let root = by_id.get(first_root)?;
    let roots: Vec<serde_json::Value> = root_ids
        .iter()
        .filter_map(|id| by_id.get(id))
        .map(|n| {
            serde_json::json!({
                "id": n.node_id,
                "uri": n.uri,
                "header": n.header,
            })
        })
        .collect();

    Some(serde_json::json!({
        "root": root.node_id,
        "rootUri": root.uri,
        "rootHeader": root.header,
        "roots": roots,
        "maxDepth": max_depth,
        "maxNodes": max_nodes,
        "nodes": node_values,
        "edges": edge_values,
    }))
}

fn linked_object_edges(
    edges: &[tcl_bigip::graph::ObjectEdge],
    depth_of: &HashMap<&str, u64>,
) -> Vec<serde_json::Value> {
    // Only edges whose both ends survived the walk, so the client never
    // draws an arrow to a node it was not given.
    edges
        .iter()
        .filter(|e| {
            depth_of.contains_key(e.source_id.as_str())
                && depth_of.contains_key(e.target_id.as_str())
        })
        .map(|e| {
            serde_json::json!({
                "source": e.source_id,
                "target": e.target_id,
                "viaProperty": e.via_property,
                "viaKind": e.via_kind,
            })
        })
        .collect()
}

/// Compute the cleanup report and deletion script for the supplied configurations.
#[must_use]
pub fn cleanup_payload<S: BuildHasher>(
    sources: &[(String, String)],
    keep_paths: &HashSet<String, S>,
) -> Option<serde_json::Value> {
    let graph = build_graph(sources);
    let mut uri_list: Vec<String> = sources.iter().map(|(u, _)| u.clone()).collect();
    uri_list.sort();
    let report = tcl_bigip::cleanup::compute_cleanup(&graph, &uri_list, keep_paths, &[]);
    // The crate already renders this report in the shape the clients
    // read, so it is parsed rather than rebuilt field by field.
    serde_json::from_str::<serde_json::Value>(&tcl_bigip::cleanup::report_to_json(&report)).ok()
}

fn build_graph(sources: &[(String, String)]) -> tcl_bigip::graph::ObjectGraph {
    let ctx = tcl_bigip::graph::GraphContext::new();
    let parsed: Vec<(String, tcl_bigip::parser::driver::BigipConfig)> = sources
        .iter()
        .map(|(uri, text)| {
            (
                uri.clone(),
                tcl_bigip::parser::driver::parse_bigip_conf(text, "Common"),
            )
        })
        .collect();
    let configs: Vec<(String, &tcl_bigip::parser::driver::BigipConfig)> =
        parsed.iter().map(|(u, c)| (u.clone(), c)).collect();
    tcl_bigip::graph::build_bigip_object_graph(sources, &configs, &ctx)
}

/// Run the partition rename and return the rewritten source.
///
/// The name rules are the engine's: it refuses an empty name, a path
/// rather than a bare name, and `/Common` in either direction. Repeating
/// those checks here would be a second rulebook to keep in step, so the
/// engine's error is passed through as the message the client shows.
pub fn rename_partition(
    uri: &str,
    source: &str,
    current: &str,
    new_name: &str,
) -> Result<String, String> {
    // The engine quotes its own arguments; the names still must not carry
    // a quote that would end the string early.
    if current.contains('"') || new_name.contains('"') {
        return Err("partition names must not contain quotes".to_owned());
    }
    let query = format!(r#"rename_partition("{current}", "{new_name}")"#);
    let sources = vec![(uri.to_owned(), source.to_owned())];
    let options = tcl_bigip_query::runner::QueryOptions::default();

    let result = tcl_bigip_query::runner::run_query(&query, &sources, &options)
        .map_err(|e| e.to_string())?;
    let Some((_, applied)) = result.edits_per_file.into_iter().next() else {
        return Err(format!("no partition named '{current}' in this file"));
    };
    if applied.new_source == source {
        return Err(format!("no partition named '{current}' in this file"));
    }

    // A rewrite the parser can no longer read is a corrupt file, and the
    // client applies this edit without review.
    let reparsed = tcl_bigip::parser::driver::parse_bigip_conf(&applied.new_source, "Common");
    let original = tcl_bigip::parser::driver::parse_bigip_conf(source, "Common");
    if reparsed.objects.len() != original.objects.len() {
        return Err("the rename changed how the file parses and was not applied".to_owned());
    }
    Ok(applied.new_source)
}

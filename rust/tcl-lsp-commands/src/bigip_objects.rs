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

use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::BuildHasher;

use bigip_conf::graph::{Edge, Sources, Stanza};
use bigip_object::View;
use f5q_query::view::{TextSource, listed_partition, read_view};

/// One object as the clients model it, at the depth it was reached.
///
/// `sourceOrigin` is always null: the clients read the field, but the
/// graph does not track how a stanza reached the file, and inventing a
/// value would be worse than saying nothing.
fn linked_object_node(
    node: &Stanza<'_>,
    depth: u64,
    source: &str,
    index: &tcl_lexer::LineIndex,
) -> Option<serde_json::Value> {
    let span = node.object.span()?;
    let start = index.position_at_utf16(u32::try_from(span.start).ok()?, source);
    let end = index.position_at_utf16(u32::try_from(span.end).ok()?, source);
    Some(serde_json::json!({
        "id": node.id,
        "uri": node.file,
        "module": node.module,
        "objectType": node.object_type,
        "identifier": node.name,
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

/// The objects a walk reached, in that order, with the links it read.
struct Walk {
    /// Each object's id and the fewest links from a root to it.
    reached: Vec<(String, u64)>,
    edges: Vec<Edge>,
}

/// Breadth-first from every root, out to `max_depth` hops and at most
/// `max_nodes` objects.
///
/// Stopping the walk on `max_nodes`, rather than truncating afterwards, is
/// what lets the caller emit only edges whose both ends are present.
fn walk_linked_objects(
    sources: &Sources<'_>,
    by_id: &HashMap<&str, &Stanza<'_>>,
    root_ids: &[&str],
    max_depth: u64,
    max_nodes: usize,
) -> Walk {
    let mut walk = Walk {
        reached: Vec::new(),
        edges: Vec::new(),
    };
    let mut seen: HashSet<String> = HashSet::new();
    let mut queue: VecDeque<(String, u64)> = VecDeque::new();
    for id in root_ids {
        if seen.insert((*id).to_owned()) {
            queue.push_back(((*id).to_owned(), 0));
        }
    }
    while let Some((id, depth)) = queue.pop_front() {
        let links = by_id
            .get(id.as_str())
            .map_or_else(Vec::new, |stanza| sources.edges(stanza.object));
        walk.reached.push((id, depth));
        if depth < max_depth {
            for edge in &links {
                if seen.len() >= max_nodes {
                    break;
                }
                if by_id.contains_key(edge.target.as_str()) && seen.insert(edge.target.clone()) {
                    queue.push_back((edge.target.clone(), depth + 1));
                }
            }
        }
        walk.edges.extend(links);
    }
    walk.edges.retain(|edge| seen.contains(&edge.target));
    walk
}

/// The graph walk behind `tcl-lsp.extractLinkedObjects`.
#[must_use]
pub fn linked_objects_payload(
    sources: &[(String, String)],
    cursors: &[(String, usize)],
    max_depth: u64,
    max_nodes: usize,
) -> Option<serde_json::Value> {
    let view = object_view(sources);
    let files = file_texts(sources);
    let graph = Sources::new(&view, &files);
    let stanzas = graph.stanzas();

    let root_ids: Vec<&str> = cursors
        .iter()
        .filter_map(|(uri, offset)| {
            stanzas
                .iter()
                .find(|stanza| {
                    &stanza.file == uri
                        && stanza
                            .object
                            .span()
                            .is_some_and(|span| (span.start..span.end).contains(offset))
                })
                .map(|stanza| stanza.id.as_str())
        })
        .collect();
    let first_root = *root_ids.first()?;
    let by_id: HashMap<&str, &Stanza<'_>> = stanzas
        .iter()
        .map(|stanza| (stanza.id.as_str(), stanza))
        .collect();

    let walk = walk_linked_objects(&graph, &by_id, &root_ids, max_depth, max_nodes);

    let source_indices: HashMap<_, _> = files
        .iter()
        .map(|(uri, text)| (*uri, (*text, tcl_lexer::LineIndex::new_lsp(text))))
        .collect();
    let node_values: Vec<serde_json::Value> = walk
        .reached
        .iter()
        .map(|(id, depth)| {
            let node = by_id.get(id.as_str())?;
            let (source, index) = source_indices.get(node.file.as_str())?;
            linked_object_node(node, *depth, source, index)
        })
        .collect::<Option<_>>()?;

    let root = by_id.get(first_root)?;
    let roots: Vec<serde_json::Value> = root_ids
        .iter()
        .filter_map(|id| by_id.get(id))
        .map(|stanza| {
            serde_json::json!({
                "id": stanza.id,
                "uri": stanza.file,
                "header": stanza.header,
            })
        })
        .collect();

    Some(serde_json::json!({
        "root": root.id,
        "rootUri": root.file,
        "rootHeader": root.header,
        "roots": roots,
        "maxDepth": max_depth,
        "maxNodes": max_nodes,
        "nodes": node_values,
        "edges": walk.edges.iter().map(linked_object_edge).collect::<Vec<_>>(),
    }))
}

fn linked_object_edge(edge: &Edge) -> serde_json::Value {
    serde_json::json!({
        "source": edge.source,
        "target": edge.target,
        "viaProperty": edge.field,
        "viaKind": edge.target_kind,
    })
}

/// Compute the cleanup report and deletion script for the supplied configurations.
#[must_use]
pub fn cleanup_payload<S: BuildHasher>(
    sources: &[(String, String)],
    keep_paths: &HashSet<String, S>,
) -> Option<serde_json::Value> {
    let view = object_view(sources);
    let report = bigip_conf::cleanup::compute_cleanup(&view, &file_texts(sources), keep_paths, &[]);
    // The crate already renders this report in the shape the clients
    // read, so it is parsed rather than rebuilt field by field.
    serde_json::from_str::<serde_json::Value>(&bigip_conf::cleanup::report_to_json(&report)).ok()
}

fn file_texts(sources: &[(String, String)]) -> Vec<(&str, &str)> {
    sources
        .iter()
        .map(|(uri, text)| (uri.as_str(), text.as_str()))
        .collect()
}

fn object_view(sources: &[(String, String)]) -> View {
    let partitions: Vec<_> = sources
        .iter()
        .map(|(_, text)| listed_partition(text))
        .collect();
    let texts: Vec<_> = sources
        .iter()
        .zip(&partitions)
        .map(|((uri, text), partition)| TextSource {
            uri,
            text,
            partition: partition.as_deref().unwrap_or("Common"),
        })
        .collect();
    read_view(&texts).0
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
    let options = f5q_query::runner::QueryOptions::default();

    let result =
        f5q_query::runner::run_query(&query, &sources, &options).map_err(|e| e.to_string())?;
    let Some((_, applied)) = result.edits_per_file.into_iter().next() else {
        return Err(format!("no partition named '{current}' in this file"));
    };
    if applied.new_source == source {
        return Err(format!("no partition named '{current}' in this file"));
    }

    // A rewrite the parser can no longer read is a corrupt file, and the
    // client applies this edit without review.
    let reparsed = bigip_conf::parser::driver::parse_bigip_conf(&applied.new_source, "Common");
    let original = bigip_conf::parser::driver::parse_bigip_conf(source, "Common");
    if reparsed.objects.len() != original.objects.len() {
        return Err("the rename changed how the file parses and was not applied".to_owned());
    }
    Ok(applied.new_source)
}

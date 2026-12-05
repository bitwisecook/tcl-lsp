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

use tcl_diagnostics::analyser::Analyser;
use tcl_diagnostics::auto_path_eval::{
    FoldedPathConstants, OriginalSourcePathExpression, PathConstantAssignments,
};
use tcl_ide_names::source_graph::{RunEdge, RunEdgeKind, RunOrder, RunPoint};
use tcl_ide_workspace::workspace_index::{
    CallSite, WorkspaceDiagnosticSourceContext, WorkspaceIndex,
};

mod project_source_action_tests;
mod tests;

fn analyse(source: &str) -> tcl_diagnostics::analyser::AnalysisResult {
    Analyser::new().analyse(source, "tcl8.6")
}

#[test]
fn document_end_follows_every_straight_removal_but_no_foreign_one() {
    crate::install_surfaces();
    let install = concat!(
        "rename auto_import savedPrelude\n",
        "namespace eval ::library {\n    proc p {} {}\n    namespace export p\n}\n",
        "namespace eval ::app {namespace import ::library::*}\n",
    );
    let removal = "namespace eval ::app {namespace forget ::library::p}";
    let call = "namespace eval ::app {\n    p\n}\n";
    let local_source = format!("{install}{removal}\n{call}");
    let remote_source = format!("{install}{call}");
    let local = analyse(&local_source);
    let remote = analyse(&remote_source);
    let other = analyse(removal);
    let target = ["::app::p".to_owned()];
    let end_call = |source: &str| CallSite {
        uri: "file:///app.tcl",
        at: u32::try_from(source.rfind("    p\n").unwrap() + 4).unwrap(),
        enclosing_body: None,
    };
    let mut index = WorkspaceIndex::from_documents([("file:///app.tcl", &local)]);
    index.set_source_resolver(fixture_target, no_path_constants);
    assert_eq!(
        index.resolve_wildcard_import_for_binding("p", &target, end_call(&local_source)),
        None
    );
    let mut index = WorkspaceIndex::from_documents([
        ("file:///app.tcl", &remote),
        ("file:///other.tcl", &other),
    ]);
    index.set_source_resolver(fixture_target, no_path_constants);
    assert_eq!(
        index
            .resolve_wildcard_import_for_binding("p", &target, end_call(&remote_source))
            .as_deref(),
        Some("::library::p")
    );
}

#[test]
fn original_source_order_context_keeps_full_input_and_missing_body_owners_unknown() {
    crate::install_surfaces();
    let source = "proc pending {} {set body 1}\nset root 2\n";
    let mut analysis = analyse(source);
    let span = analysis
        .original_definition_body_span(u32::try_from(source.find("set body").unwrap()).unwrap());
    assert!(span.is_some());
    assert!(WorkspaceDiagnosticSourceContext::for_analysis(&analysis).is_some());
    analysis.all_procs.clear();
    assert_eq!(
        analysis.original_definition_body_span(
            u32::try_from(source.find("set body").unwrap()).unwrap()
        ),
        span
    );
    let input = analysis.resolved_input.as_ref().unwrap();
    let mut foreign = analysis.clone();
    foreign.resolved_input = Some(tcl_model::input::ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        tcl_registry::model::ingress::resolve_environment("tcl8.4").default_context_registry(),
        input.lexer_config(),
    ));
    let mut changed = analysis.clone();
    changed.body_lexer_config.as_mut().unwrap().strict_quoting ^= true;
    analysis.resolved_input = None;
    for missing in [&analysis, &changed, &foreign] {
        assert!(WorkspaceDiagnosticSourceContext::for_analysis(missing).is_none());
    }
}

fn fixture_target(
    _uri: &str,
    _path: &str,
    expression: Option<&OriginalSourcePathExpression>,
    _offset: u32,
    _assignments: &PathConstantAssignments,
    _imports: &FoldedPathConstants,
) -> Option<String> {
    match expression?.file_reference_value()? {
        "child.tcl" => Some("file:///child.tcl".to_owned()),
        "parent.tcl" => Some("file:///parent.tcl".to_owned()),
        _ => None,
    }
}

fn no_path_constants(
    _: &str,
    _: &PathConstantAssignments,
    _: &FoldedPathConstants,
) -> FoldedPathConstants {
    FoldedPathConstants::default()
}

#[test]
fn original_source_graph_uses_real_points_and_preserves_cycle_and_re_source_refusal() {
    crate::install_surfaces();
    let parent_uri = "file:///parent.tcl";
    let child_uri = "file:///child.tcl";
    let parent_source = "set before 1\nsource child.tcl\nsource child.tcl\nset after 2\n";
    let cycle_source = "set child 1\nsource parent.tcl\n";
    let parent = analyse(parent_source);
    let child = analyse("set child 1\n");
    let mut index = WorkspaceIndex::from_documents([(parent_uri, &parent), (child_uri, &child)]);
    index.set_source_resolver(fixture_target, no_path_constants);
    let indexed = index.resolved_source_edges();
    let first_offset = u32::try_from(parent_source.find("child.tcl").unwrap()).unwrap();
    let first = indexed
        .iter()
        .find(|edge| {
            edge.parent == parent_uri && edge.child == child_uri && edge.at == first_offset
        })
        .expect("first genuine source edge")
        .clone();
    assert_eq!(first.enclosing_body, None);
    let repeat = RunEdge {
        at: u32::try_from(parent_source.rfind("child.tcl").unwrap()).unwrap(),
        ..first.clone()
    };
    let cycle = RunEdge {
        parent: child_uri.to_owned(),
        child: parent_uri.to_owned(),
        at: u32::try_from(cycle_source.find("parent.tcl").unwrap()).unwrap(),
        enclosing_body: None,
        kind: RunEdgeKind::Source,
    };
    let before = RunPoint {
        uri: parent_uri,
        at: 0,
        enclosing_body: None,
    };
    let child_entry = RunPoint {
        uri: child_uri,
        at: 0,
        enclosing_body: None,
    };
    let order = RunOrder::build(std::slice::from_ref(&first));
    assert!(order.navigation_precedence(before, child_entry).is_some());
    let order = RunOrder::build(&[first.clone(), repeat]);
    assert!(order.navigation_precedence(before, child_entry).is_none());
    let order = RunOrder::build(&[first, cycle]);
    assert!(order.navigation_comparison(before, child_entry).is_none());
}

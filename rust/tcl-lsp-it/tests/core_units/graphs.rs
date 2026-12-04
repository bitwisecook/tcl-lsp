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

use std::fmt::Write as _;
use tcl_cli_support::graphs::{
    GraphSourceInputDecline, call_graph, dataflow_graph_with_source_input, symbol_graph,
};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::CommandRegistry;

#[test]
fn graph_calls_keep_consumed_names_as_references() {
    super::install_surfaces();
    let source = "proc target {} {return ok}; proc caller {} {info body target; target}; info body target; target";
    let profile = tcl_catalogue::profile_for_dialect("tcl9.0");
    let registry = tcl_catalogue::registry_for_dialect("tcl9.0");
    let calls = call_graph(source, registry.facts(), profile);
    let edges = calls["edges"].as_array().unwrap();
    let incoming: Vec<_> = edges
        .iter()
        .filter(|edge| edge["callee"] == "::target")
        .collect();
    assert_eq!(incoming.len(), 2, "{calls}");
    for caller in ["::caller", "<top-level>"] {
        let edge = incoming
            .iter()
            .find(|edge| edge["caller"] == caller)
            .unwrap();
        assert_eq!(edge["call_sites"].as_array().unwrap().len(), 1, "{calls}");
    }
    let symbols = symbol_graph(source, profile);
    assert_eq!(
        symbols["proc_references"]["::target"]
            .as_array()
            .unwrap()
            .len(),
        4,
        "{symbols}"
    );
}

#[test]
fn graph_calls_use_terminal_alias_identity_without_borrowing_a_displaced_proc() {
    super::install_surfaces();
    let source = "proc target {} {return ok}\nproc alias {} {return displaced}\ninterp alias {} alias {} target\nalias\n";
    let profile = tcl_catalogue::profile_for_dialect("tcl9.0");
    let registry = tcl_catalogue::registry_for_dialect("tcl9.0");
    let calls = call_graph(source, registry.facts(), profile);
    let edges = calls["edges"].as_array().unwrap();
    assert!(
        edges.iter().any(|edge| {
            edge["caller"] == "<top-level>"
                && edge["callee"] == "::target"
                && edge["call_sites"]
                    .as_array()
                    .is_some_and(|sites| sites.len() == 1)
        }),
        "{calls}"
    );
    assert!(
        edges.iter().all(|edge| edge["callee"] != "::alias"),
        "{calls}"
    );
    let symbols = symbol_graph(source, profile);
    assert!(
        symbols["proc_references"].get("::alias").is_none(),
        "{symbols}"
    );
}

#[test]
fn original_dataflow_warnings_keep_selected_source_availability_and_path_ordinals() {
    super::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let mut catalogue = CommandRegistry::build_default();
    let mut descriptor = catalogue.get("file").unwrap().clone();
    descriptor.name = "purge";
    descriptor.surface = Some(tcl_dialect::model::SpecSurface::TCL86_PLUS);
    catalogue.insert(descriptor);
    let registry = std::sync::Arc::new(catalogue);
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let mut config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    config.braced_var = tcl_dialect::BracedVarStyle::FirstClose;
    let input = |environment| {
        ResolvedAnalysisInput::new(
            profile,
            profile,
            std::sync::Arc::new(
                tcl_registry::model::ingress::resolve_environment(environment)
                    .default_context_registry()
                    .with_command_store(std::sync::Arc::clone(&registry)),
            ),
            config,
        )
    };
    let current = input("tcl9.1");
    let older = input("tcl8.4");
    let source = "interp alias {} remove {} purge delete --; remove ${a{b}c}";
    let graph = dataflow_graph_with_source_input(source, registry.facts(), Some(&current)).unwrap();
    let warnings = graph["taint_warnings"].as_array().unwrap();
    let warning = warnings
        .iter()
        .find(|warning| warning["code"] == "W313")
        .expect("actual graph reports the retained conditional destructive path");
    assert_eq!(warning["variable"], "a{b");
    let start = usize::try_from(warning["source_span"][0].as_u64().unwrap()).unwrap();
    let end = usize::try_from(warning["source_span"][1].as_u64().unwrap()).unwrap();
    assert_eq!(&source[start..end], "${a{b}c}");
    let unavailable =
        dataflow_graph_with_source_input(source, registry.facts(), Some(&older)).unwrap();
    assert!(
        unavailable["taint_warnings"]
            .as_array()
            .unwrap()
            .iter()
            .all(|warning| warning["code"] != "W313")
    );
    assert!(matches!(
        dataflow_graph_with_source_input(source, registry.facts(), None),
        Err(GraphSourceInputDecline::MissingSourceInput)
    ));
    let foreign =
        tcl_registry::model::ingress::resolve_environment("jim").default_context_registry();
    assert!(matches!(
        dataflow_graph_with_source_input(source, foreign.commands().facts(), Some(&current)),
        Err(GraphSourceInputDecline::ForeignCommandStore)
    ));
}

#[test]
fn deeply_nested_namespaces_survive_symbol_graph() {
    const DEPTH: usize = 80;
    super::install_surfaces();
    let mut source = String::new();
    for i in 0..DEPTH {
        let _ = writeln!(source, "namespace eval ns{i} {{");
    }
    source.push_str("proc leaf {} { return 1 }\n");
    for _ in 0..DEPTH {
        source.push_str("}\n");
    }
    let graph = std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(move || {
            symbol_graph(
                &source,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            )
        })
        .unwrap()
        .join()
        .unwrap();
    assert!(graph.get("scopes").is_some());
}

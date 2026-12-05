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

//! Moved from `tcl-compiler/src/auto_path_eval/path_constants/original.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_diagnostics::analyser::types::AnalysisResult;
use tcl_diagnostics::auto_path_eval::*;
use tcl_lexer::LexerConfig;

fn retained_input(
    profile: &'static tcl_dialect::DialectProfile,
    config: LexerConfig,
) -> tcl_model::input::ResolvedAnalysisInput {
    let generation = tcl_registry::model::ingress::context_for_profile(profile);
    let mut commands = generation.commands().project_for_profile(profile);
    commands.insert_ambient_package("example", "1.0");
    let actual = std::sync::Arc::new(generation.with_command_store(std::sync::Arc::new(commands)));
    tcl_model::input::ResolvedAnalysisInput::new(profile, profile, actual, config)
}

fn capture_analysis(
    source: &str,
    profile: &'static tcl_dialect::DialectProfile,
    config: LexerConfig,
) -> AnalysisResult {
    tcl_diagnostics::analyser::Analyser::new()
        .with_resolved_input(retained_input(profile, config))
        .analyse(source, profile.name)
}

#[test]
fn original_path_name_domains_keep_empty_scalar_and_parenthesised_namespace_literals() {
    crate::install_surfaces();
    // naming.navigation.retained-path-source-inventory
    // docs/design/analysis/name-resolution-proofs/retained-path-source-inventory.md
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = LexerConfig::for_profile(Some(profile));
    let source = "set {} /EMPTY; namespace eval {N(x)} {variable local /P}";
    let analysis = capture_analysis(source, profile, config);
    let inventory = constant_path_assignments_from_analysis(source, &analysis).unwrap();
    assert!(inventory.iter().any(|write| write.name.is_empty()));
    assert!(inventory.iter().any(|write| write.name == "::N(x)::local"));
    let span = inventory.namespace_body_spans().next().unwrap();
    assert_eq!(source.get(span.as_range()), Some("variable local /P"));
}

#[test]
fn original_path_folding_keeps_selected_first_close_variable_grammar() {
    crate::install_surfaces();
    // naming.navigation.retained-path-source-inventory
    // docs/design/analysis/name-resolution-proofs/retained-path-source-inventory.md
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let source = "set a\\{b /RIGHT; set a /WRONG; set result ${a{b}/x";
    let config = LexerConfig {
        braced_var: tcl_dialect::BracedVarStyle::FirstClose,
        ..LexerConfig::for_profile(Some(profile))
    };
    let analysis = capture_analysis(source, profile, config);
    let inventory = constant_path_assignments_from_analysis(source, &analysis).unwrap();
    let constants = tcl_diagnostics::auto_path_eval::fold_constant_assignments(&inventory, None);
    assert_eq!(
        constants.get("result").map(String::as_str),
        Some("/RIGHT/x")
    );
    let unavailable = "proc file {args} {}; set result [file join /tmp sub]";
    let analysis = capture_analysis(unavailable, profile, config);
    let inventory = constant_path_assignments_from_analysis(unavailable, &analysis).unwrap();
    assert!(inventory.iter().all(|write| !matches!(write.value, PathConstantValue::Raw { ref text, literal: false } if text.contains("file join"))));
}

#[test]
fn original_path_inventory_keeps_full_input_scalar_names_and_absolute_namespace_scopes() {
    crate::install_surfaces();
    // naming.navigation.retained-path-source-inventory
    // docs/design/analysis/name-resolution-proofs/retained-path-source-inventory.md
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = LexerConfig {
        braced_var: tcl_dialect::BracedVarStyle::FirstClose,
        ..LexerConfig::for_profile(Some(profile))
    };
    let source = "set {path(open} /ROOT; set {literal$é} /UNICODE; namespace eval N {variable local /N; source $local/a.tcl}";
    let analysis = capture_analysis(source, profile, config);
    assert!(
        analysis
            .resolved_input
            .as_ref()
            .unwrap()
            .borrowed_context_registry()
            .context()
            .ambient_package("example")
    );
    let inventory = constant_path_assignments_from_analysis(source, &analysis).unwrap();
    assert!(inventory.iter().any(|write| write.name == "path(open"));
    assert!(inventory.iter().any(|write| write.name == "literal$é"));
    let span = inventory.namespace_body_spans().next().unwrap();
    assert_eq!(
        source.get(span.as_range()),
        Some("variable local /N; source $local/a.tcl")
    );
    assert!(
        inventory
            .iter()
            .any(|write| write.name == "::N::local" && write.at == span.start())
    );
    assert!(
        constant_path_assignments_from_analysis(&source.replace("/ROOT", "/FAIL"), &analysis)
            .is_none()
    );
    let mut stale = analysis.clone();
    stale.body_lexer_config = Some(LexerConfig::for_profile(Some(profile)));
    assert!(constant_path_assignments_from_analysis(source, &stale).is_none());
    assert!(constant_path_assignments_from_analysis(source, &AnalysisResult::default()).is_none());
}
#[test]
fn original_path_producer_full_chunked_and_restored_batches_keep_actual_input() {
    crate::install_surfaces();
    // naming.navigation.retained-path-source-inventory
    // docs/design/analysis/name-resolution-proofs/retained-path-source-inventory.md
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = LexerConfig {
        braced_var: tcl_dialect::BracedVarStyle::FirstClose,
        ..LexerConfig::for_profile(Some(profile))
    };
    let input = retained_input(profile, config);
    let source = "set a\\{b /ROOT\nset {literal$é} /UNICODE\nset result ${a{b}/leaf\n";
    let full = tcl_diagnostics::analyser::Analyser::new()
        .with_resolved_input(input.clone())
        .analyse(source, profile.name);
    let commands = tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config);
    let chunks = commands.into_iter().map(|command| vec![command]).collect();
    let (chunked, mut snapshots) = tcl_diagnostics::analyser::Analyser::new()
        .with_resolved_input(input.clone())
        .analyse_chunked(source, chunks, profile.name);
    assert_eq!(
        full.path_constant_assignments,
        chunked.path_constant_assignments
    );
    assert_eq!(snapshots[0].result.path_constant_assignments.len(), 1);
    assert_eq!(snapshots[1].result.path_constant_assignments.len(), 2);
    assert_eq!(chunked.path_constant_assignments.len(), 3);
    let constants = tcl_diagnostics::auto_path_eval::fold_constant_assignments(
        &chunked.path_constant_assignments,
        None,
    );
    assert_eq!(
        constants.get("result").map(String::as_str),
        Some("/ROOT/leaf")
    );

    let changed = source.replace("/leaf", "/next");
    let commands =
        tcl_source::segment::segment_commands_with_offset_and_config(&changed, 0, config);
    let mut restored = tcl_diagnostics::analyser::Analyser::new();
    restored.restore(snapshots.remove(1));
    let resumed = restored.analyse_commands(&changed, &commands[2..], profile.name, true);
    let fresh = tcl_diagnostics::analyser::Analyser::new()
        .with_resolved_input(input)
        .analyse(&changed, profile.name);
    assert_eq!(
        resumed.path_constant_assignments,
        fresh.path_constant_assignments
    );
    assert_eq!(resumed.path_constant_assignments.len(), 3);
    let constants = tcl_diagnostics::auto_path_eval::fold_constant_assignments(
        &resumed.path_constant_assignments,
        None,
    );
    assert_eq!(
        constants.get("result").map(String::as_str),
        Some("/ROOT/next")
    );
}

#[test]
fn original_path_producer_keeps_explicit_source_seed_and_declines_replaced_setter() {
    crate::install_surfaces();
    // naming.navigation.retained-path-source-inventory
    // docs/design/analysis/name-resolution-proofs/retained-path-source-inventory.md
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = LexerConfig::for_profile(Some(profile));
    let source = "variable dir /ROOT; set dir /NEXT";
    let analysis = tcl_diagnostics::analyser::Analyser::new()
        .with_resolved_input(retained_input(profile, config))
        .analyse_with_source_namespace(source, profile.name, "::N");
    let inventory = &analysis.path_constant_assignments;
    assert_eq!(inventory.len(), 2);
    assert!(inventory.iter().all(|write| write.name == "::N::dir"));
    assert_eq!(
        inventory[1].value,
        PathConstantValue::Raw {
            text: "/NEXT".to_owned(),
            literal: true
        }
    );
    let unavailable = "proc set {args} {}; set dir /FAIL";
    let analysis = capture_analysis(unavailable, profile, config);
    assert!(analysis.path_constant_assignments.iter().all(
        |write| !matches!(&write.value, PathConstantValue::Raw { text, .. } if text == "/FAIL")
    ));
    assert_eq!(
        analysis.path_constant_assignments,
        constant_path_assignments_from_analysis(unavailable, &analysis).unwrap()
    );
}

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

//! Moved from `tcl-compiler/src/auto_path_eval/source_expression.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;
use tcl_binding::registry_invocation::source_structure::source_registry_words;
use tcl_diagnostics::analyser::types::AnalysisResult;
use tcl_diagnostics::auto_path_eval::*;
use tcl_lexer::NativeWord;
use tcl_model::input::ResolvedAnalysisInput;

fn last_value(
    source: &str,
    profile: &'static tcl_dialect::DialectProfile,
    config: tcl_lexer::LexerConfig,
) -> (AnalysisResult, NativeWord) {
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::context_for_profile(profile),
        config,
    );
    let analysis = tcl_diagnostics::analyser::Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name);
    let commands = tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config);
    let words = source_registry_words(source, &analysis, commands.last().unwrap()).unwrap();
    let word = words.operands()[1]
        .as_ref()
        .unwrap()
        .word()
        .unwrap()
        .clone();
    (analysis, word)
}

fn analysed(source: &str) -> AnalysisResult {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = tcl_lexer::LexerConfig::for_profile(Some(profile));
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::context_for_profile(profile),
        config,
    );
    tcl_diagnostics::analyser::Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name)
}

#[test]
fn original_source_target_plans_keep_selected_words_and_inventory_currency() {
    crate::install_surfaces();
    // naming.navigation.retained-path-source-inventory
    // docs/design/analysis/name-resolution-proofs/retained-path-source-inventory.md
    let source =
        "interp alias {} build {} file join {/ROOT with space}; source [build {literal$é.tcl}]";
    let analysis = analysed(source);
    let [target] = analysis.source_targets.as_slice() else {
        panic!("one source row required");
    };
    let expression = capture_source_target_path_expression(&analysis, target).unwrap();
    assert_eq!(
        expression
            .evaluate(Some("/ROOT/main.tcl"), &|_| None)
            .as_deref(),
        Some("/ROOT with space/literal$é.tcl")
    );
    assert!(expression.matches_analysis(&analysis));
    assert!(expression.matches_assignments(&analysis.path_constant_assignments));
    let mut reporting = target.clone();
    reporting.raw_path = "unrelated.tcl".into();
    reporting.is_literal = true;
    assert_eq!(
        capture_source_target_path_expression(&analysis, &reporting),
        Some(expression.clone())
    );
    let separately_analysed = analysed(source);
    assert!(!expression.matches_analysis(&separately_analysed));
    assert!(!expression.matches_assignments(&separately_analysed.path_constant_assignments));
    let mut missing = analysis.clone();
    missing.resolved_input = None;
    assert!(capture_source_target_path_expression(&missing, target).is_none());
    let mut stale = analysis.clone();
    stale.body_lexer_config = None;
    assert!(capture_source_path_expression_at_analysis(&stale, target.range).is_none());
    for source in [
        "proc file {args} {}; source [file join /ROOT child.tcl]",
        "rename file moved; interp alias {} file {} list; source [file join /ROOT child.tcl]",
        "source [file join {*}$parts]",
    ] {
        let analysis = analysed(source);
        assert!(
            !analysis.source_targets.is_empty(),
            "source row is a necessary premise: {source}"
        );
        for target in &analysis.source_targets {
            assert!(
                capture_source_target_path_expression(&analysis, target).is_none(),
                "{source}"
            );
        }
    }
}

#[test]
fn original_auto_path_plans_split_completed_assignment_values_only() {
    // naming.navigation.retained-path-source-inventory
    // docs/design/analysis/name-resolution-proofs/retained-path-source-inventory.md
    use tcl_diagnostics::auto_path_eval::PathConstantLookup;
    crate::install_surfaces();
    for (source, expected) in [
        (
            "set auto_path {/ROOT/a {/ROOT with space}}",
            vec!["/ROOT/a", "/ROOT with space"],
        ),
        (
            "set auto_path [file join /ROOT {a b}]",
            vec!["/ROOT/a", "b"],
        ),
        (
            "lappend auto_path [file join /ROOT {a b}]",
            vec!["/ROOT/a b"],
        ),
        (
            "set auto_path {/ROOT/é {/ROOT/literal$}}",
            vec!["/ROOT/é", "/ROOT/literal$"],
        ),
        (
            "interp alias {} build {} file join /ROOT; lappend auto_path [build {literal$é}]",
            vec!["/ROOT/literal$é"],
        ),
    ] {
        let analysis = analysed(source);
        let [entry] = analysis.auto_path_entries.as_slice() else {
            panic!("one original mutation row required: {source}");
        };
        let expression = capture_source_auto_path_expression(&analysis, entry).unwrap();
        let constants = tcl_diagnostics::auto_path_eval::fold_constant_assignments(
            &analysis.path_constant_assignments,
            Some("/ROOT/main.tcl"),
        );
        assert_eq!(
            expression
                .evaluate(Some("/ROOT/main.tcl"), &|name| constants
                    .at(entry.range.start())
                    .path_constant(name))
                .unwrap(),
            expected,
            "{source}"
        );
        assert!(expression.matches_analysis(&analysis));
        let mut report = entry.clone();
        report.raw_path = "unrelated".into();
        assert_eq!(
            capture_source_auto_path_expression(&analysis, &report),
            Some(expression)
        );
        report.form = match entry.form {
            tcl_binding::declarations::AutoPathForm::Assign => {
                tcl_binding::declarations::AutoPathForm::Append
            }
            tcl_binding::declarations::AutoPathForm::Append => {
                tcl_binding::declarations::AutoPathForm::Assign
            }
        };
        assert!(capture_source_auto_path_expression(&analysis, &report).is_none());
    }
    for source in [
        "namespace eval N {lappend auto_path /ROOT}",
        "proc local {} {set auto_path /ROOT}",
        "proc file {args} {}; lappend auto_path [file join /ROOT leaf]",
        "rename file moved; interp alias {} file {} list; set auto_path [file join /ROOT leaf]",
    ] {
        let analysis = analysed(source);
        assert!(
            !analysis.auto_path_entries.is_empty(),
            "original row required: {source}"
        );
        for entry in &analysis.auto_path_entries {
            assert!(
                capture_source_auto_path_expression(&analysis, entry).is_none(),
                "{source}"
            );
        }
    }
    let source = "set auto_path \"{/ROOT/a\"";
    let analysis = analysed(source);
    let entry = analysis
        .auto_path_entries
        .first()
        .expect("original complete argument");
    let expression =
        capture_source_auto_path_expression(&analysis, entry).expect("literal source plan");
    assert!(
        expression
            .evaluate(Some("/ROOT/main.tcl"), &|_| None)
            .is_none()
    );
}

#[test]
fn original_source_path_operations_keep_alias_targets_and_bound_values_separate() {
    crate::install_surfaces();
    // naming.navigation.retained-path-source-inventory
    // docs/design/analysis/name-resolution-proofs/retained-path-source-inventory.md
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = tcl_lexer::LexerConfig::for_profile(Some(profile));
    for (source, expected) in [
        (
            "interp alias {} build {} file join {/ROOT with space}; set path [build {literal$é}]",
            "/ROOT with space/literal$é",
        ),
        (
            "rename file moved; set path [moved join /ROOT leaf]",
            "/ROOT/leaf",
        ),
        (
            "interp alias {} norm {} file normalize; set path [norm /ROOT/a/../leaf]",
            "/ROOT/leaf",
        ),
        (
            "interp alias {} current {} info script; set path [file dirname [current]]",
            "/ROOT",
        ),
    ] {
        let (analysis, word) = last_value(source, profile, config);
        let expression = capture_source_path_expression(source, &analysis, &word).unwrap();
        assert_eq!(
            expression
                .evaluate(Some("/ROOT/main.tcl"), &|_| None)
                .as_deref(),
            Some(expected),
            "{source}"
        );
        let constants = tcl_diagnostics::auto_path_eval::fold_constant_assignments(
            &analysis.path_constant_assignments,
            Some("/ROOT/main.tcl"),
        );
        assert_eq!(constants.get("path").map(String::as_str), Some(expected));
    }
    for source in [
        "rename file moved; interp alias {} file {} list; set path [file join /ROOT leaf]",
        "proc file {args} {}; set path [file join /ROOT leaf]",
        "set path [file join {*}$parts]",
        "set path [file join /ROOT leaf; list elsewhere]",
    ] {
        let (analysis, word) = last_value(source, profile, config);
        assert!(
            capture_source_path_expression(source, &analysis, &word).is_none(),
            "{source}"
        );
        let constants = tcl_diagnostics::auto_path_eval::fold_constant_assignments(
            &analysis.path_constant_assignments,
            None,
        );
        assert!(constants.get("path").is_none(), "{source}");
    }
}

#[test]
fn original_source_path_parts_keep_selected_variable_roots_and_missing_premises() {
    crate::install_surfaces();
    // naming.navigation.retained-path-source-inventory
    // docs/design/analysis/name-resolution-proofs/retained-path-source-inventory.md
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = tcl_lexer::LexerConfig {
        braced_var: tcl_dialect::BracedVarStyle::FirstClose,
        ..tcl_lexer::LexerConfig::for_profile(Some(profile))
    };
    let source = "set path ${a{b}/leaf";
    let (analysis, word) = last_value(source, profile, config);
    let expression = capture_source_path_expression(source, &analysis, &word).unwrap();
    assert_eq!(
        expression
            .evaluate(None, &|name| (name == "a{b").then(|| "/ROOT".to_owned()))
            .as_deref(),
        Some("/ROOT/leaf")
    );
    assert!(
        expression
            .evaluate(None, &|name| (name == "a").then(|| "/WRONG".to_owned()))
            .is_none()
    );
    assert!(capture_source_path_expression(source, &AnalysisResult::default(), &word).is_none());
    assert!(
        capture_source_path_expression(&source.replace("leaf", "tail"), &analysis, &word).is_none()
    );
    let mut foreign = analysis.clone();
    foreign.resolved_input = Some(ResolvedAnalysisInput::new(
        profile,
        profile,
        Arc::new(
            analysis
                .resolved_input
                .as_ref()
                .unwrap()
                .borrowed_context_registry()
                .with_command_store(Arc::new(tcl_registry::CommandRegistry::build_default())),
        ),
        config,
    ));
    assert!(capture_source_path_expression(source, &foreign, &word).is_none());
    let mut stale = analysis.clone();
    stale.body_lexer_config = Some(tcl_lexer::LexerConfig::for_profile(Some(profile)));
    assert!(capture_source_path_expression(source, &stale, &word).is_none());
    // naming.source.original-crlf-evaluation-channels
    // docs/design/analysis/name-resolution-proofs/source-original-crlf-evaluation-channels.md
    // Direct source evaluation preserves CRLF; file loading owns translation.
    let literal_source = "set path \"${root}/one\r\ntwo\\$literal\"";
    let (analysis, word) = last_value(literal_source, profile, config);
    let expression = capture_source_path_expression(literal_source, &analysis, &word).unwrap();
    assert_eq!(
        expression
            .evaluate(None, &|name| (name == "root").then(|| "/ROOT".to_owned()))
            .as_deref(),
        Some("/ROOT/one\r\ntwo$literal"),
    );
    for source in ["set path $a(index)", "set path ${a(index)}"] {
        let (analysis, word) = last_value(source, profile, config);
        assert!(capture_source_path_expression(source, &analysis, &word).is_none());
    }
}

#[test]
fn original_source_path_jim_script_advice_requires_current_known_input_and_explicit_filename() {
    crate::install_surfaces();
    // naming.navigation.retained-path-source-inventory
    // docs/design/analysis/name-resolution-proofs/retained-path-source-inventory.md
    let profile = tcl_registry::model::ingress::resolve_environment("jim").analyser_profile();
    let config = tcl_lexer::LexerConfig::for_profile(Some(profile));
    let source = "set path [info script]";
    let (analysis, word) = last_value(source, profile, config);
    let expression = capture_source_path_expression(source, &analysis, &word).unwrap();
    assert_eq!(
        expression
            .evaluate(Some("/ROOT/main.tcl"), &|_| None)
            .as_deref(),
        Some("/ROOT/main.tcl")
    );
    assert!(expression.evaluate(None, &|_| None).is_none());
    let unknown = tcl_dialect::DialectProfile::projected_from_point(
        "source-path-jim079",
        &[],
        "Unknown Jim source path recipe",
        tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_79),
    )
    .intern();
    let unknown_input = ResolvedAnalysisInput::new(
        unknown,
        unknown,
        tcl_registry::model::ingress::context_for_profile(unknown),
        tcl_lexer::LexerConfig::for_profile(Some(unknown)),
    );
    let unknown_analysis = tcl_diagnostics::analyser::Analyser::new()
        .with_resolved_input(unknown_input)
        .analyse(source, unknown.name);
    assert!(capture_source_path_expression(source, &unknown_analysis, &word).is_none());
}

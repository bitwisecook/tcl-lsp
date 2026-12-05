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

//! Moved from `tcl-compiler/src/analyser/bounds_checks/source_index.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_diagnostics::analyser::DiagnosticSubject;
use tcl_diagnostics::analyser::RegistrySourceDiagnosticKind;

use tcl_core_types::DiagCode;
use tcl_diagnostics::analyser::types::Diagnostic;

use std::sync::Arc;
use tcl_diagnostics::analyser::{Analyser, AnalysisResult};
use tcl_model::input::ResolvedAnalysisInput;

fn input(
    context: Arc<tcl_registry::model::ContextRegistry>,
    grammar: tcl_dialect::LexerGrammar,
) -> ResolvedAnalysisInput {
    // The authored naming domain is Logical; catalogue availability and
    // number grammar are independently supplied. No Native entry follows.
    let mut profile = tcl_dialect::DialectProfile::plain_tcl().clone();
    profile.grammar = grammar;
    let profile = profile.intern();
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        context,
        tcl_lexer::LexerConfig::for_file_grammar(grammar),
    );
    assert!(input.has_logical_source_name_context());
    input
}
fn current_input() -> ResolvedAnalysisInput {
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl9.0").default_context_registry();
    input(
        context,
        tcl_dialect::DialectProfile::find("tcl9.0")
            .expect("authored Tcl 9.0 grammar")
            .grammar,
    )
}
fn analyse(source: &str, input: &ResolvedAnalysisInput) -> (Analyser, AnalysisResult) {
    let mut analyser = Analyser::new().with_resolved_input(input.clone());
    let result = analyser.analyse(source, "tcl");
    assert!(result.analysis_context_unavailable.is_none());
    (analyser, result)
}
fn indices(result: &AnalysisResult) -> Vec<&Diagnostic> {
    result
        .diagnostics
        .iter()
        .filter(|diagnostic| matches!(diagnostic.code, DiagCode::W230 | DiagCode::W232))
        .collect()
}
#[test]
fn original_index_bounds_select_aliases_moves_and_reject_source_replacements() {
    crate::install_surfaces();
    // naming.diagnostic.registry-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
    let input = current_input();
    for source in [
        "::lindex {a b} 9",
        "rename lindex Held; Held {a b} 9",
        "interp alias {} at {} lindex; at {a b} 9",
        "interp alias {} at {} lindex {λ $literal}; at 9",
        "rename string Held; Held index {ab} 9",
    ] {
        let (_, result) = analyse(source, &input);
        let diagnostics = indices(&result);
        assert_eq!(diagnostics.len(), 1, "{source}");
        let Some(DiagnosticSubject::RegistrySource(subject)) = diagnostics[0].subject() else {
            panic!("original source subject: {source}")
        };
        assert_eq!(subject.kind(), RegistrySourceDiagnosticKind::IndexBounds);
    }
    for source in [
        "proc lindex args {return CUSTOM}; lindex {a b} 9",
        "rename lindex {}; lindex {a b} 9",
        "namespace eval custom {proc lindex args {return CUSTOM}}; ::custom::lindex {a b} 9",
        "interp alias {} at {} lindex; rename lindex Held; at {a b} 9",
        "proc string args {return CUSTOM}; string index {ab} 9",
    ] {
        let (_, result) = analyse(source, &input);
        assert!(indices(&result).is_empty(), "{source}");
    }
}

/// No release is selected, so a non-ASCII operand has no known length (Tcl
/// 8.4–8.6 decode a script in the system encoding); the multibyte text
/// stands before the operand instead.
#[test]
fn original_index_subjects_keep_captured_ordinals_unicode_and_written_pair_geometry() {
    crate::install_surfaces();
    // naming.diagnostic.registry-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
    let input = current_input();
    let source = "set λé 1; interp alias {} at {} string range {ab} 9; at 12";
    let (_, result) = analyse(source, &input);
    let diagnostics = indices(&result);
    assert_eq!(diagnostics.len(), 1);
    let diagnostic = diagnostics[0];
    assert_eq!(
        &source[diagnostic.span.start() as usize..diagnostic.span.end() as usize],
        "9"
    );
    let Some(DiagnosticSubject::RegistrySource(subject)) = diagnostic.subject() else {
        panic!("typed original subject")
    };
    assert_eq!(subject.argument(), Some(2));
    assert_eq!(subject.written_argument(), None);
    let source = "set λé 1; string range {ab} 9 12";
    let (_, result) = analyse(source, &input);
    let diagnostics = indices(&result);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(
        &source[diagnostics[0].span.start() as usize..diagnostics[0].span.end() as usize],
        "9 12"
    );
}

/// The index advice needs the selected catalogue to carry the command: the
/// same source under an older catalogue states nothing. (The private
/// refusals of a foreign, missing or stale owner on the retained words are
/// not observable through a public entry and are no longer asserted.)
#[test]
fn original_index_advice_retains_availability() {
    crate::install_surfaces();
    // naming.diagnostic.registry-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
    let current = current_input();
    let source = "string insert {λé} -1 VALUE";
    let (_, result) = analyse(source, &current);
    assert_eq!(indices(&result).len(), 1);
    let context = current.context_registry();
    let older = Arc::new(
        tcl_registry::model::ingress::static_context_for("tcl8.4")
            .with_command_store(Arc::clone(context.commands())),
    );
    let older_input = input(older, current.analyser_profile().grammar);
    let (_, older_result) = analyse(source, &older_input);
    assert_eq!(
        indices(&older_result),
        [] as [&tcl_diagnostics::analyser::types::Diagnostic; 0]
    );
}

/// Nested list paths: `lindex` checks each path index against the list the
/// previous index selects, and a path it cannot read stays silent.
/// (The supplemental-literal projection of an alias-captured invocation is
/// private and no longer asserted.)
#[test]
fn original_index_nested_list_paths() {
    crate::install_surfaces();
    let input = current_input();
    for source in [
        "lindex {{a b}} 0 1",
        "lindex {{a b}} $first 9",
        "lindex {a b} {*}$indices",
    ] {
        let (_, result) = analyse(source, &input);
        assert!(indices(&result).is_empty(), "{source}");
    }
    let source = "lindex {{a b}} 0 2";
    let (_, result) = analyse(source, &input);
    let diagnostics = indices(&result);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(
        &source[diagnostics[0].span.start() as usize..diagnostics[0].span.end() as usize],
        "2"
    );
    assert!(diagnostics[0].message.contains("2 element"));
}

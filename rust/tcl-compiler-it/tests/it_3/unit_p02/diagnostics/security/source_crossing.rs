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

//! Moved from `tcl-compiler/src/analyser/diagnostics/security/source_crossing.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;
use tcl_core_types::DiagCode;
use tcl_diagnostics::analyser::Analyser;
use tcl_diagnostics::analyser::Diagnostic;
use tcl_diagnostics::analyser::RegistrySourceDiagnosticKind;
use tcl_diagnostics::analyser::{AnalysisResult, DiagnosticSubject};
use tcl_model::input::ResolvedAnalysisInput;

fn input(context: Arc<tcl_registry::model::ContextRegistry>) -> ResolvedAnalysisInput {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        context,
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    assert!(input.has_logical_source_name_context());
    input
}
fn current_input() -> ResolvedAnalysisInput {
    input(tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry())
}
fn analyse(source: &str, input: &ResolvedAnalysisInput) -> Analyser {
    let mut analyser = Analyser::new().with_resolved_input(input.clone());
    analyser.result = analyser.analyse(source, "tcl");
    analyser
}
fn findings(result: &AnalysisResult, code: DiagCode) -> Vec<&Diagnostic> {
    result
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == code)
        .collect()
}

#[test]
fn original_frame_reparse_keeps_possible_layouts_alias_prefixes_and_whole_words() {
    crate::install_surfaces();
    // naming.diagnostic.registry-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
    let input = current_input();
    for source in [
        "uplevel 1 \"pré $value\"",
        "uplevel $first $second",
        "rename uplevel Held; Held 1 pre$value",
        "interp alias {} run {} uplevel 1; run \"pré $value\"",
    ] {
        let analyser = analyse(source, &input);
        let diagnostics = findings(&analyser.result, DiagCode::W301);
        assert_eq!(
            diagnostics.len(),
            1,
            "{source}: {:?}",
            analyser.result.diagnostics
        );
        let Some(DiagnosticSubject::RegistrySource(subject)) = diagnostics[0].subject() else {
            panic!("source frame subject")
        };
        assert_eq!(subject.kind(), RegistrySourceDiagnosticKind::ScriptReparse);
        assert_eq!(
            subject.argument(),
            Some(usize::from(!source.contains("$first")))
        );
        if source.starts_with("interp alias") {
            assert_eq!(subject.written_argument(), Some(0));
            assert_eq!(&source[diagnostics[0].span.as_range()], "\"pré $value\"");
        }
    }
    for source in [
        "uplevel 1 $body",
        "uplevel 1 {set x $value}",
        "interp alias {} make {} list set x; uplevel 1 [make $value]",
        "proc uplevel args {return CUSTOM}; uplevel 1 pre$value",
        "namespace eval custom {proc uplevel args {return CUSTOM}}; ::custom::uplevel 1 pre$value",
        "interp alias {} run {} uplevel 1; rename uplevel Held; run pre$value",
    ] {
        let analyser = analyse(source, &input);
        assert!(
            findings(&analyser.result, DiagCode::W301).is_empty(),
            "{source}: {:?}",
            analyser.result.diagnostics
        );
    }
}

#[test]
fn original_interpreter_reparse_uses_selected_script_words_without_path_or_value_drift() {
    crate::install_surfaces();
    // naming.diagnostic.registry-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
    let input = current_input();
    for (source, argument, written, text) in [
        ("interp ev $child \"pré $script\"", 2, 2, "\"pré $script\""),
        (
            "interp alias {} run {} interp eval {}; run $script",
            2,
            0,
            "$script",
        ),
        (
            "interp alias {} run {} interp invokehidden {} -namespace ::N; run $command ARG",
            4,
            0,
            "$command",
        ),
        (
            "interp invokehidden $child -namespace $namespace $command ARG",
            4,
            4,
            "$command",
        ),
        ("interp invokehidden $child -- $command", 3, 3, "$command"),
        (
            "rename interp Held; Held eval $child $script",
            2,
            2,
            "$script",
        ),
    ] {
        let analyser = analyse(source, &input);
        let diagnostics = findings(&analyser.result, DiagCode::W312);
        assert_eq!(
            diagnostics.len(),
            1,
            "{source}: {:?}",
            analyser.result.diagnostics
        );
        assert_eq!(&source[diagnostics[0].span.as_range()], text);
        let Some(DiagnosticSubject::RegistrySource(subject)) = diagnostics[0].subject() else {
            panic!("source interpreter subject")
        };
        assert_eq!(subject.kind(), RegistrySourceDiagnosticKind::ScriptReparse);
        assert_eq!(subject.argument(), Some(argument));
        assert_eq!(subject.written_argument(), Some(written));
    }
    for source in [
        "interp eval $child literal tail",
        "interp eval $child {set x $value}",
        "interp invokehidden $child -namespace $namespace literal $arg",
        "interp invokehidden $child -namespace",
        "interp invokehidden $child -unknown $command",
        "interp eval $child [list set x $value]",
        "interp alias {} run {} interp eval {}; proc interp args {return CUSTOM}; run $script",
        "interp alias {} run {} interp eval {}; rename interp Held; run $script",
        "namespace eval custom {proc interp args {return CUSTOM}}; ::custom::interp eval $child $script",
    ] {
        let analyser = analyse(source, &input);
        assert!(
            findings(&analyser.result, DiagCode::W312).is_empty(),
            "{source}: {:?}",
            analyser.result.diagnostics
        );
    }
}

#[test]
fn original_crossing_advice_keeps_selected_option_availability() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let current = current_input();
    let older = Arc::new(
        tcl_registry::model::ingress::static_context_for("tcl8.4")
            .with_command_store(Arc::clone(current.context_registry().commands())),
    );
    assert!(Arc::ptr_eq(
        current.context_registry().commands(),
        older.commands()
    ));
    let source = "interp invokehidden $child -namespace ::N $command";
    assert_eq!(
        findings(&analyse(source, &current).result, DiagCode::W312).len(),
        1
    );
    assert_eq!(
        findings(&analyse(source, &input(older)).result, DiagCode::W312),
        [] as [&tcl_diagnostics::analyser::types::Diagnostic; 0]
    );
    let source = "uplevel 1 \"pré $value\"; interp eval $child $script";
    let analyser = analyse(source, &current);
    assert_eq!(findings(&analyser.result, DiagCode::W301).len(), 1);
    assert_eq!(findings(&analyser.result, DiagCode::W312).len(), 1);
}

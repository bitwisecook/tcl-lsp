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

//! Moved from `tcl-compiler/src/analyser/diagnostics/security/source_patterns.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;
use tcl_core_types::DiagCode;
use tcl_diagnostics::analyser::Analyser;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_diagnostics::analyser::Diagnostic;
use tcl_diagnostics::analyser::DiagnosticSubject;
use tcl_diagnostics::analyser::RegistrySourceDiagnosticKind;
use tcl_diagnostics::analyser::Severity;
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
fn findings(result: &AnalysisResult) -> Vec<&Diagnostic> {
    result
        .diagnostics
        .iter()
        .filter(|finding| finding.code == DiagCode::W303)
        .collect()
}
#[test]
fn original_pattern_shape_keeps_captured_ordinals_and_list_field_spans() {
    crate::install_surfaces();
    // naming.diagnostic.registry-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
    let input = current_input();
    for (source, argument, written, path, span) in [
        (
            "interp alias {} rx {} regexp -nocase {^((é+)+)\\1$}; rx literal",
            1,
            None,
            vec![],
            "{^((é+)+)\\1$}",
        ),
        (
            "interp alias {} rx {} regexp -nocase; rename rx moved; moved {^((é+)+)\\1$} literal",
            1,
            Some(0),
            vec![],
            "{^((é+)+)\\1$}",
        ),
        (
            "rename regexp Held; Held \"^((é+)+)\\\\1$\" literal",
            0,
            Some(0),
            vec![],
            "\"^((é+)+)\\\\1$\"",
        ),
        (
            "interp alias {} choose {} switch -regexp; choose $s {^((é+)+)\\\\1$ {BODY} default {OTHER}}",
            2,
            Some(1),
            vec![0],
            "^((é+)+)\\\\1$",
        ),
        (
            "interp alias {} choose {} switch -regexp literal {^((é+)+)\\\\1$ {BODY}}; choose",
            2,
            None,
            vec![0],
            "^((é+)+)\\\\1$",
        ),
        (
            "switch -regexp $s {^((a+)+)\\\\1$ {FIRST} ^((é+)+)\\\\1$ {SECOND} default {OTHER}}",
            2,
            Some(2),
            vec![0],
            "^((a+)+)\\\\1$",
        ),
    ] {
        let analyser = analyse(source, &input);
        let found = findings(&analyser.result);
        assert_eq!(
            found.len(),
            if source.contains("SECOND") { 2 } else { 1 },
            "{source}: {:?}",
            analyser.result.diagnostics
        );
        assert_eq!(&source[found[0].span.as_range()], span);
        assert_eq!(found[0].severity, Severity::Warning);
        let Some(DiagnosticSubject::RegistrySource(subject)) = found[0].subject() else {
            panic!("selected pattern subject")
        };
        assert_eq!(subject.kind(), RegistrySourceDiagnosticKind::PatternShape);
        assert_eq!(subject.argument(), Some(argument));
        assert_eq!(subject.written_argument(), written);
        assert_eq!(subject.list_element_path(), path.as_slice());
        if found.len() == 2 {
            let Some(DiagnosticSubject::RegistrySource(second)) = found[1].subject() else {
                panic!("second field")
            };
            assert_eq!(second.list_element_path(), &[2]);
            assert_eq!(&source[second.span().as_range()], "^((é+)+)\\\\1$");
        }
    }
}

#[test]
fn original_pattern_shape_uses_selected_modes_targets_and_availability() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let baseline = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let mut registry = baseline
        .commands()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let mut regex = registry.get("regexp").unwrap().clone();
    regex.name = "pattern_current";
    regex.surface = Some(tcl_dialect::model::SpecSurface::TCL86_PLUS);
    registry.insert(regex);
    let current = Arc::new(baseline.with_command_store(Arc::new(registry)));
    let older = Arc::new(
        tcl_registry::model::ingress::static_context_for("tcl8.4")
            .with_command_store(Arc::clone(current.commands())),
    );
    assert!(Arc::ptr_eq(current.commands(), older.commands()));
    let source = "pattern_current {^((a+)+)\\1$} literal";
    assert_eq!(
        findings(&analyse(source, &input(Arc::clone(&current))).result).len(),
        1
    );
    assert_eq!(
        findings(&analyse(source, &input(older)).result),
        [] as [&tcl_diagnostics::analyser::types::Diagnostic; 0]
    );
    let current = input(current);
    for source in [
        "regsub -all {^((a+)+)\\1$} literal replacement out",
        "lsearch -regexp $items {^((a+)+)\\1$}",
        "switch -regexp $s {^((a+)+)\\1$} $body default $other",
        "switch -reg $s {^((a+)+)\\\\1$ {BODY}}",
    ] {
        assert_eq!(
            findings(&analyse(source, &current).result).len(),
            1,
            "{source}"
        );
    }
    for source in [
        "proc regexp args {return CUSTOM}; regexp {^((a+)+)\\1$} literal",
        "namespace eval custom {proc regexp args {return CUSTOM}}; custom::regexp {^((a+)+)\\1$} literal",
        "interp alias {} rx {} regexp; rename regexp Held; rx {^((a+)+)\\1$} literal",
        "interp alias {} rx {} regexp; rename regexp {}; rx {^((a+)+)\\1$} literal",
        "regexp $option {^((a+)+)\\1$} literal",
        "regexp {*}$options {^((a+)+)\\1$} literal",
        "switch $option $s {^((a+)+)\\\\1$ {BODY}}",
        "switch -glob $s {^((a+)+)\\\\1$ {BODY}}",
        "switch -exact $s {^((a+)+)\\\\1$ {BODY}}",
        "string match {^((a+)+)\\1$} literal",
        "lsearch $items {^((a+)+)\\1$}",
    ] {
        assert!(
            findings(&analyse(source, &current).result).is_empty(),
            "{source}"
        );
    }
}

#[test]
fn original_pattern_list_geometry_keeps_the_full_selected_grammar() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let input = current_input();
    let source =
        r"switch -regexp $s {\^((é+)+)\\1$ {BODY} # {COMMENT_PATTERN} ; {SEPARATOR_PATTERN}}";
    let analyser = analyse(source, &input);
    let found = findings(&analyser.result);
    assert_eq!(found.len(), 1);
    assert_eq!(&source[found[0].span.as_range()], r"\^((é+)+)\\1$");
    let malformed = "switch -regexp $s {^((é+)+)\\\\1$ \"unterminated}";
    assert_eq!(
        findings(&analyse(malformed, &input).result),
        [] as [&tcl_diagnostics::analyser::types::Diagnostic; 0]
    );
    let mut config = input.lexer_config();
    config.list_parse = tcl_dialect::ListParse::Lenient;
    let lenient = ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        input.context_registry(),
        config,
    );
    let lenient_result = analyse(malformed, &lenient);
    assert_eq!(findings(&lenient_result.result).len(), 1);
    assert_eq!(
        &malformed[findings(&lenient_result.result)[0].span.as_range()],
        "^((é+)+)\\\\1$"
    );
}

#[test]
fn original_pattern_shape_values_require_the_complete_original_cu() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let input = current_input();
    for source in [
        "proc f {} {set p {^((a+)+)\\1$}; regexp $p literal}",
        "interp alias {} store {} set; proc f {} {store p {^((a+)+)\\1$}; regexp $p literal}",
        "proc f {} {set {$p} {^((a+)+)\\1$}; regexp ${$p} literal}",
        "proc f {} {set {p(open} {^((a+)+)\\1$}; regexp ${p(open} literal}",
    ] {
        let analyser = analyse(source, &input);
        let found = findings(&analyser.result);
        assert_eq!(
            found.len(),
            1,
            "{source}: {:?}",
            analyser.result.diagnostics
        );
        let Some(DiagnosticSubject::RegistrySource(subject)) = found[0].subject() else {
            panic!("proven original pattern")
        };
        assert_eq!(
            subject.supplemental_literals(),
            &[(0, "^((a+)+)\\1$".to_owned())]
        );
        assert_eq!(subject.list_element_path(), [] as [usize; 0]);
    }
    for source in [
        "proc f {p} {regexp $p literal}",
        "proc f {} {set p {^((a+)+)\\1$}; set p safe; regexp $p literal}",
        "proc set args {return CUSTOM}; proc f {} {set p {^((a+)+)\\1$}; regexp $p literal}",
    ] {
        assert!(
            findings(&analyse(source, &input).result).is_empty(),
            "{source}"
        );
    }
}

#[test]
fn original_pattern_shape_keeps_a_proven_mode_and_original_literal_clause() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let input = current_input();
    let source = "proc f {s} {set mode -regexp; switch $mode $s {^((é+)+)\\\\1$ {BODY}}}";
    let analyser = analyse(source, &input);
    let found = findings(&analyser.result);
    assert_eq!(found.len(), 1);
    assert_eq!(&source[found[0].span.as_range()], "^((é+)+)\\\\1$");
    let Some(DiagnosticSubject::RegistrySource(subject)) = found[0].subject() else {
        panic!("selected clause")
    };
    assert_eq!(subject.list_element_path(), &[0]);
    assert_eq!(
        subject.supplemental_literals(),
        &[(0, "-regexp".to_owned())]
    );
}

#[test]
fn original_pattern_shape_keeps_whole_source_and_per_item_parity() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let input = current_input();
    for source in [
        "# Unicode prefix é\nproc f {} {set p {^((a+)+)\\1$}; regexp $p literal}",
        "interp alias {} rx {} regexp -nocase; proc f {} {rx {^((é+)+)\\1$} literal}",
        "proc f {s} {switch -regexp $s {^((é+)+)\\\\1$ {BODY} default {OTHER}}}",
    ] {
        let whole = analyse(source, &input);
        let mut item = Analyser::new().with_resolved_input(input.clone());
        let result = item.analyse_per_item(source, "tcl");
        assert_eq!(findings(&result), findings(&whole.result), "{source}");
        assert_eq!(findings(&result).len(), 1);
    }
}

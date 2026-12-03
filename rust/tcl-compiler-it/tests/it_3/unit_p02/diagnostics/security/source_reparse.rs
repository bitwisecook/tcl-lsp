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

//! Moved from `tcl-compiler/src/analyser/diagnostics/security/source_reparse.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;
use tcl_compiler::analyser::Analyser;
use tcl_compiler::analyser::Diagnostic;
use tcl_compiler::analyser::RegistrySourceDiagnosticKind;
use tcl_compiler::analyser::{AnalysisResult, DiagnosticSubject};
use tcl_core_types::DiagCode;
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
fn original_reparse_diagnostics_keep_alias_targets_and_known_source_barriers() {
    crate::install_surfaces();
    // naming.diagnostic.registry-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
    // Original source descriptor advice, not a result or entered worker.
    let input = current_input();
    for source in [
        "::eval $script",
        "rename eval Held; Held $script",
        "interp alias {} run {} eval; run $script",
        "interp alias {} run {} eval {set local}; run $script",
    ] {
        let analyser = analyse(source, &input);
        let diagnostics = findings(&analyser.result, DiagCode::W101);
        assert_eq!(
            diagnostics.len(),
            1,
            "{source}: {:?}",
            analyser.result.diagnostics
        );
        let Some(DiagnosticSubject::RegistrySource(subject)) = diagnostics[0].subject() else {
            panic!("original reparse subject")
        };
        assert_eq!(subject.kind(), RegistrySourceDiagnosticKind::ScriptReparse);
        assert_eq!(subject.written_argument(), Some(0));
        if source.contains("{set local}") {
            assert_eq!(subject.argument(), Some(1));
        }
        assert_eq!(&source[diagnostics[0].span.as_range()], "$script");
    }
    for source in [
        "proc eval args {return CUSTOM}; eval $script",
        "rename eval {}; eval $script",
        "namespace eval custom {proc eval args {return CUSTOM}}; ::custom::eval $script",
        "interp alias {} run {} eval; rename eval Held; run $script",
        "interp eval $child $script",
        "uplevel 1 $script",
    ] {
        let analyser = analyse(source, &input);
        assert!(
            findings(&analyser.result, DiagCode::W101).is_empty(),
            "{source}: {:?}",
            analyser.result.diagnostics
        );
    }
}

#[test]
fn original_list_idiom_uses_the_child_schema_and_retains_concat_and_shadow_warnings() {
    crate::install_surfaces();
    // naming.diagnostic.registry-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
    let input = current_input();
    for source in [
        "eval [list set x $value]",
        "interp alias {} make {} list set x; eval [make $value]",
        "rename list Held; eval [Held set x $value]",
        "eval [{list} set x $value]",
    ] {
        let analyser = analyse(source, &input);
        assert!(
            findings(&analyser.result, DiagCode::W101).is_empty(),
            "{source}: {:?}",
            analyser.result.diagnostics
        );
    }
    for source in [
        "eval [concat set x $value]",
        "interp alias {} join {} concat; eval [join set x $value]",
        "proc list args {return CUSTOM}; eval [list set x $value]",
        "interp alias {} make {} list; proc list args {return CUSTOM}; eval [make set x $value]",
        "eval [list SAFE; set local $value]",
    ] {
        let analyser = analyse(source, &input);
        assert_eq!(
            findings(&analyser.result, DiagCode::W101).len(),
            1,
            "{source}: {:?}",
            analyser.result.diagnostics
        );
    }
}

#[test]
fn original_reparse_fix_keeps_whole_quoted_unicode_span_and_review_premise() {
    crate::install_surfaces();
    // naming.diagnostic.registry-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
    let input = current_input();
    let source = "interp alias {} run {} eval; run \"pré $value\"";
    let analyser = analyse(source, &input);
    let diagnostic = findings(&analyser.result, DiagCode::W101)[0];
    assert_eq!(&source[diagnostic.span.as_range()], "\"pré $value\"");
    let [fix] = diagnostic.fixes.as_slice() else {
        panic!("one source rewrite suggestion")
    };
    assert_eq!(fix.span, diagnostic.span);
    assert_eq!(fix.new_text, "[list pré $value]");
    assert_eq!(
        fix.safety,
        tcl_compiler::analyser::FixSafety::RequiresReview
    );
    let Some(DiagnosticSubject::RegistrySource(subject)) = diagnostic.subject() else {
        panic!("original quoted subject")
    };
    assert_eq!(subject.argument(), Some(0));
    assert_eq!(subject.written_argument(), Some(0));
    let quoting = analyse("eval \"pré {$value}\"", &input);
    let quoted = findings(&quoting.result, DiagCode::W101);
    assert_eq!(
        quoted.len(),
        1,
        "literal braces in a quoted word do not stop substitution"
    );
    assert!(
        quoted[0].fixes.is_empty(),
        "the proposal cannot reuse quoted literal braces as script delimiters"
    );
    for source in [r"eval pré\$value", "eval {pré $value}", "eval pré{literal}"] {
        let analyser = analyse(source, &input);
        assert!(
            findings(&analyser.result, DiagCode::W101).is_empty(),
            "{source}"
        );
    }
}

#[test]
fn original_nested_reparse_keeps_both_aliases_and_declines_replaced_child_or_parent() {
    crate::install_surfaces();
    // naming.diagnostic.registry-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
    let input = current_input();
    for source in [
        "eval [::subst $tmpl]",
        "rename subst Held; eval [Held $tmpl]",
        "interp alias {} run {} eval {set local}; interp alias {} render {} subst -nocommands; run [render $tmpl]",
        "uplevel 1 [subst $tmpl]",
    ] {
        let analyser = analyse(source, &input);
        let diagnostics = findings(&analyser.result, DiagCode::W309);
        assert_eq!(
            diagnostics.len(),
            1,
            "{source}: {:?}",
            analyser.result.diagnostics
        );
        let Some(DiagnosticSubject::RegistrySource(subject)) = diagnostics[0].subject() else {
            panic!("nested original subject")
        };
        assert_eq!(subject.kind(), RegistrySourceDiagnosticKind::ScriptReparse);
        assert_eq!(
            subject.written_argument(),
            Some(usize::from(source.starts_with("uplevel")))
        );
        if source.contains("{set local}") {
            assert_eq!(subject.argument(), Some(1));
        }
        assert!(source[diagnostics[0].span.as_range()].starts_with('['));
    }
    for source in [
        "proc subst args {return CUSTOM}; eval [subst $tmpl]",
        "proc eval args {return CUSTOM}; eval [subst $tmpl]",
        "interp alias {} render {} subst; rename subst Held; eval [render $tmpl]",
        "eval [list subst $tmpl]",
        "eval [subst $tmpl; list SAFE]",
    ] {
        let analyser = analyse(source, &input);
        assert!(
            findings(&analyser.result, DiagCode::W309).is_empty(),
            "{source}: {:?}",
            analyser.result.diagnostics
        );
    }
}

#[test]
fn original_reparse_selection_retains_actual_availability() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let baseline = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let mut registry = baseline
        .commands()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let mut descriptor = registry.get("eval").unwrap().clone();
    descriptor.name = "run_current";
    descriptor.surface = Some(tcl_dialect::model::SpecSurface::TCL86_PLUS);
    registry.insert(descriptor);
    let current = Arc::new(baseline.with_command_store(Arc::new(registry)));
    let older = Arc::new(
        tcl_registry::model::ingress::static_context_for("tcl8.4")
            .with_command_store(Arc::clone(current.commands())),
    );
    assert!(Arc::ptr_eq(current.commands(), older.commands()));
    let input = input(current);
    let source = "run_current [subst $tmpl]";
    let analyser = analyse(source, &input);
    assert_eq!(findings(&analyser.result, DiagCode::W101).len(), 1);
    assert_eq!(findings(&analyser.result, DiagCode::W309).len(), 1);
    let unavailable = analyse(source, &self::input(older));
    assert_eq!(
        findings(&unavailable.result, DiagCode::W101),
        [] as [&tcl_compiler::analyser::types::Diagnostic; 0]
    );
    assert_eq!(
        findings(&unavailable.result, DiagCode::W309),
        [] as [&tcl_compiler::analyser::types::Diagnostic; 0]
    );
}

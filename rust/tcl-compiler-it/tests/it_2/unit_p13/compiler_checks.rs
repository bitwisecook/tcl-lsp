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

//! Moved from `tcl-compiler/src/compiler_checks.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_core_types::DiagCode;
use tcl_diagnostics::compiler_checks::*;
use tcl_model::diagnostic::{Category, FixSafety, Producer};
use tcl_registry::CommandRegistry;

fn registry() -> CommandRegistry {
    let mut r = CommandRegistry::build_default();
    r.load_irules();
    r
}

#[test]
fn conditional_pairing_diagnostic_keeps_its_withdrawn_authoring_subject_across_registries() {
    crate::install_surfaces();
    let environment = tcl_registry::model::resolve_known_environment("f5-irules").unwrap();
    let context = environment.default_context_registry();
    let config = tcl_lexer::LexerConfig::from_grammar(environment.grammar());
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        environment.analyser_profile(),
        environment.unit_profile(),
        context.clone(),
        config,
    );
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_with_analysis_input(
        "when HTTP_REQUEST {HTTP::payload}",
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: context.commands().facts(),
            defer_top_level: false,
            config,
            dialect: Some(environment.unit_profile()),
            external_call_sites: None,
            declared_commands: None,
        },
        None,
        &input,
    );
    // The IRULE1006 pairing reaches users through `run_all_checks`.
    let diagnostics = run_all_checks(
        &unit,
        context.commands().facts(),
        Some(environment.unit_profile()),
    );
    let mut diagnostic = diagnostics
        .into_iter()
        .find(|diagnostic| diagnostic.code == DiagCode::Irule1006)
        .expect("IRULE1006 for HTTP::payload without HTTP::collect");
    assert_eq!(diagnostic.fixes, [] as [tcl_model::diagnostic::CodeFix; 0]);
    assert!(
        !diagnostic
            .evidence
            .source_context
            .as_ref()
            .unwrap()
            .allows_context_action_subject()
    );
    let foreign = tcl_registry::model::resolve_known_environment("tcl8.6")
        .unwrap()
        .default_context_registry();
    for registry in [context.commands(), foreign.commands(), context.commands()] {
        retain_diagnostic_source_context(
            &unit,
            registry.facts(),
            std::slice::from_mut(&mut diagnostic),
        );
        let retained = diagnostic.evidence.source_context.as_ref().unwrap();
        assert!(!retained.allows_context_action_subject());
        assert_eq!(
            retained.context_action_tier(),
            ContextActionTier::SingleNotPreferred
        );
    }
}

#[test]
fn conditional_source_flow_diagnostic_has_no_authoring_subject_in_any_registry() {
    crate::install_surfaces();
    let environment = tcl_registry::model::resolve_known_environment("f5-irules").unwrap();
    let context = environment.default_context_registry();
    let config = tcl_lexer::LexerConfig::from_grammar(environment.grammar());
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        environment.analyser_profile(),
        environment.unit_profile(),
        context.clone(),
        config,
    );
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_with_analysis_input(
        "when HTTP_REQUEST {HTTP::respond 200; HTTP::header insert X yes}",
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: context.commands().facts(),
            defer_top_level: false,
            config,
            dialect: Some(environment.unit_profile()),
            external_call_sites: None,
            declared_commands: None,
        },
        None,
        &input,
    );
    // The IRULE1201 flow finding reaches users through `run_all_checks`.
    let diagnostics = run_all_checks(
        &unit,
        context.commands().facts(),
        Some(environment.unit_profile()),
    );
    let mut diagnostic = diagnostics
        .into_iter()
        .find(|diagnostic| diagnostic.code == DiagCode::Irule1201)
        .expect("IRULE1201 for a header insert after HTTP::respond");
    assert_eq!(diagnostic.fixes, [] as [tcl_model::diagnostic::CodeFix; 0]);
    assert_eq!(
        diagnostic
            .evidence
            .source_context
            .as_ref()
            .unwrap()
            .context_action_tier(),
        ContextActionTier::None
    );
    let foreign = tcl_registry::model::resolve_known_environment("tcl8.6")
        .unwrap()
        .default_context_registry();
    for registry in [context.commands(), foreign.commands(), context.commands()] {
        retain_diagnostic_source_context(
            &unit,
            registry.facts(),
            std::slice::from_mut(&mut diagnostic),
        );
        assert!(
            !diagnostic
                .evidence
                .source_context
                .as_ref()
                .unwrap()
                .allows_context_action_subject()
        );
    }
}

/// (FP guard) `my variable count` links an object-instance variable whose
/// true intrep depends on another method's last write, not the nominal
/// return type of `my`. Before the registry fix (`oo_my.rs`'s `variable`
/// subcommand), this spuriously claimed a String->Int shimmer on `incr`.
#[test]
fn no_shimmer_for_tcloo_instance_variable_linked_via_my_variable() {
    crate::install_surfaces();
    let src = "oo::class create Counter {\n    method bump {} {\n        my variable count\n        incr count\n    }\n}\n";
    let cu = CompilationUnit::build_for(src, registry().facts(), false);
    let diags = run_all_checks(&cu, registry().facts(), None);
    let shimmer: Vec<_> = diags
        .iter()
        .filter(|d| matches!(d.code.as_str(), "S100" | "S101"))
        .collect();
    assert_eq!(
        shimmer.len(),
        0,
        "'my variable'-linked instance var must not spuriously shimmer: {shimmer:?}"
    );
}

/// A proof-gated O105 is advisory only: hint severity with no
/// auto-apply payload.  The dispatch-stability site proof licenses the
/// diagnostic under its declared entry contract; an editor code action
/// would advertise a stronger observational-safety guarantee than that
/// proof establishes, so none may be attached until an action-tier proof
/// exists.
#[test]
fn proof_gated_o105_is_a_hint_with_no_auto_fix() {
    crate::install_surfaces();
    let cu = CompilationUnit::build_for_profile(
        "llength {a b}\nllength {a b}",
        registry().facts(),
        false,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    let diags = run_all_checks(
        &cu,
        registry().facts(),
        Some(tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile()),
    );
    let o105: Vec<_> = diags
        .iter()
        .filter(|diagnostic| diagnostic.code.as_str() == "O105")
        .collect();
    assert!(!o105.is_empty(), "the proven replay must be reported");
    for diagnostic in o105 {
        assert_eq!(diagnostic.severity, Severity::Suggestion);
        assert_eq!(diagnostic.fixes, [] as [tcl_model::diagnostic::CodeFix; 0]);
    }
}

#[test]
fn run_all_checks_does_not_double_report_irule3102() {
    crate::install_surfaces();
    // IRULE3102 ownership: the analyser's per-command emitter
    // (`analyser::irules_event_checks`) reports it for the LSP/CLI
    // stream with a tight getter-word anchor; aggregating the CFG-side
    // scan here as well double-reported every site with a second,
    // wider span. `run_all_checks` must therefore stay silent — the
    // analyser end-to-end assertion lives alongside.
    let cu = CompilationUnit::build_for("set u [HTTP::uri]", registry().facts(), false)
        .with_interprocedural(
            registry().facts(),
            Some(tcl_dialect::DialectProfile::irules()),
        );
    let diagnostics = run_all_checks(
        &cu,
        registry().facts(),
        Some(tcl_dialect::DialectProfile::irules()),
    );
    assert!(
        diagnostics.iter().all(|d| d.code != DiagCode::Irule3102),
        "run_all_checks must not double-report IRULE3102: {diagnostics:?}"
    );

    // The analyser stream owns the code (single, tight instance).
    let mut analyser = tcl_diagnostics::analyser::Analyser::new();
    let result = analyser.analyse(
        "when HTTP_REQUEST {\n    set u [HTTP::uri]\n}\n",
        "f5-irules",
    );
    let hits: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|d| d.code == DiagCode::Irule3102)
        .collect();
    assert_eq!(
        hits.len(),
        1,
        "the analyser stream reports IRULE3102 exactly once: {:?}",
        result.diagnostics
    );
}

#[test]
fn run_all_checks_irule3101_gated_by_dialect() {
    crate::install_surfaces();
    // Regression: `HTTP::uri foo` is a non-slash-prefixed literal.
    // Under `f5-irules` it should warn with IRULE3101; under plain
    // Tcl it must stay silent (user-defined proc named "HTTP::uri"
    // must not trigger a high-severity error).
    // Inside an event, where an HTTP request exists (the IRULE3101 KCS
    // example); at top level there is no request to rewrite.
    let src = "when HTTP_REQUEST { HTTP::uri foo }";

    let irules_cu = CompilationUnit::build_for(src, registry().facts(), false)
        .with_interprocedural(
            registry().facts(),
            Some(tcl_dialect::DialectProfile::irules()),
        );
    let irules_diags = run_all_checks(
        &irules_cu,
        registry().facts(),
        Some(tcl_dialect::DialectProfile::irules()),
    );
    assert!(
        irules_diags.iter().any(|d| d.code == DiagCode::Irule3101),
        "expected IRULE3101 under f5-irules dialect, got {irules_diags:?}",
    );

    let plain_cu = CompilationUnit::build_for(src, registry().facts(), false);
    let plain_diags = run_all_checks(&plain_cu, registry().facts(), None);
    assert!(
        plain_diags.iter().all(|d| d.code != DiagCode::Irule3101),
        "no IRULE3101 without dialect, got {plain_diags:?}",
    );
}

#[test]
fn run_all_checks_irule_codes_gated_by_dialect() {
    crate::install_surfaces();
    let cu = CompilationUnit::build_for(
        "set u [HTTP::uri]\nHTTP::respond 200 content $u",
        registry().facts(),
        false,
    );
    let diagnostics = run_all_checks(&cu, registry().facts(), None);
    assert!(
        diagnostics
            .iter()
            .all(|d| !d.code.as_str().starts_with("IRULE")),
        "no IRULE diagnostics without dialect, got {diagnostics:?}",
    );
}

#[test]
fn run_all_checks_on_empty_source_is_empty() {
    crate::install_surfaces();
    let cu = CompilationUnit::build_for("", registry().facts(), false);
    assert_eq!(
        run_all_checks(&cu, registry().facts(), None),
        [] as [tcl_diagnostics::compiler_checks::Diagnostic; 0]
    );
}

#[test]
fn run_all_checks_reports_irule3001_end_to_end() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::irules();
    let registry = registry().project_for_profile(profile);
    let cu = CompilationUnit::build_for_profile(
        "set u [HTTP::uri]\nHTTP::respond 200 content $u",
        registry.facts(),
        false,
        profile,
    )
    .with_interprocedural(registry.facts(), Some(profile));
    let diagnostics = run_all_checks(&cu, registry.facts(), Some(profile));
    assert!(
        diagnostics.iter().any(|d| d.code == DiagCode::Irule3001
            && d.producer == Producer::CompilerCheck(Category::Taint)),
        "expected IRULE3001, got {diagnostics:?}",
    );
}

#[test]
fn run_all_checks_reports_irule3101_end_to_end() {
    crate::install_surfaces();
    let cu = CompilationUnit::build_for(
        "when HTTP_REQUEST { HTTP::uri foo }",
        registry().facts(),
        false,
    )
    .with_interprocedural(
        registry().facts(),
        Some(tcl_dialect::DialectProfile::irules()),
    );
    let diagnostics = run_all_checks(
        &cu,
        registry().facts(),
        Some(tcl_dialect::DialectProfile::irules()),
    );
    assert!(
        diagnostics.iter().any(|d| d.code == DiagCode::Irule3101
            && d.producer == Producer::CompilerCheck(Category::Taint)),
        "expected IRULE3101, got {diagnostics:?}",
    );
}

#[test]
fn run_all_checks_reports_s110_payload_roundtrip_end_to_end() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::irules();
    let registry = registry().project_for_profile(profile);
    let cu = CompilationUnit::build_for_profile(
        "when CLIENT_DATA {\n  set p [TCP::payload]\n  set q [string map {a b} $p]\n  \
         TCP::payload replace 0 100 $q\n}",
        registry.facts(),
        false,
        profile,
    )
    .with_interprocedural(registry.facts(), Some(profile));
    let diagnostics = run_all_checks(&cu, registry.facts(), Some(profile));
    let hit = diagnostics
        .iter()
        .find(|d| d.code == DiagCode::S110)
        .unwrap_or_else(|| panic!("expected S110, got {diagnostics:?}"));
    assert_eq!(hit.producer, Producer::CompilerCheck(Category::Shimmer));
    assert_eq!(hit.severity, Severity::Warning, "S110 must be a Warning");
}

#[test]
fn run_all_checks_reports_sccp_constant_branch() {
    crate::install_surfaces();
    let cu = CompilationUnit::build_for(
        "if {1} { set x 1 } else { set y 2 }",
        registry().facts(),
        false,
    );
    let diagnostics = run_all_checks(&cu, registry().facts(), None);
    // SCCP should have flagged the constant-true branch.
    let has_sccp = diagnostics
        .iter()
        .any(|d| d.producer == Producer::CompilerCheck(Category::Sccp));
    assert!(has_sccp, "expected an SCCP diagnostic, got {diagnostics:?}");
}

#[test]
fn run_all_checks_reports_w201_path_concat() {
    crate::install_surfaces();
    let src = "set x 42\nset p \"/tmp/$x\"";
    let cu = CompilationUnit::build_for(src, registry().facts(), false);
    let diagnostics = run_all_checks(&cu, registry().facts(), None);
    let w201 = diagnostics
        .iter()
        .find(|d| {
            d.code == DiagCode::W201 && d.producer == Producer::CompilerCheck(Category::Taint)
        })
        .unwrap_or_else(|| panic!("expected W201 path-concat diagnostic, got {diagnostics:?}"));
    // The `[file join …]` suggestion survives the lowering from
    // `PathConcatWarning` as two same-span fixes for review: the check's own
    // `file join` rewrite and the replacement titled with the message.
    assert_eq!(w201.fixes.len(), 2, "expected two fixes: {:?}", w201.fixes);
    let replacement = w201.fixes[0].new_text.as_str();
    assert!(
        replacement.starts_with("[file join /tmp ") && replacement.ends_with(']'),
        "unexpected replacement text: {replacement:?}",
    );
    assert_eq!(w201.fixes[0].description, "Rewrite with `file join`");
    assert_eq!(w201.fixes[1].description, w201.message);
    for fix in &w201.fixes {
        assert_eq!(fix.new_text, replacement);
        assert_eq!(fix.safety, FixSafety::RequiresReview);
        assert_eq!(fix.span, w201.span);
    }
    let fix = &w201.fixes[0];
    assert_eq!(
        &src[fix.span.start() as usize..fix.span.end() as usize],
        "\"/tmp/$x\"",
        "the fix span must cover exactly the value word",
    );
}

/// Under a non-iRules dialect the `*::payload` layout set is empty, so a
/// plain-Tcl document that merely names a `*::payload` command is silent.
#[test]
fn run_all_checks_s110_silent_outside_irules_dialect() {
    crate::install_surfaces();
    let src = "proc f {} {\n  set p [TCP::payload]\n  set q [string map {a b} $p]\n  \
               TCP::payload replace 0 100 $q\n}";
    let cu = CompilationUnit::build_for(src, registry().facts(), false);
    let diagnostics = run_all_checks(&cu, registry().facts(), None);
    assert!(
        diagnostics.iter().all(|d| d.code != DiagCode::S110),
        "S110 must not fire under plain Tcl: {diagnostics:?}"
    );
}

/// Same double-count guard for a `namespace eval` body (the other
/// synthetic body-unit kind `analysable_body_function_units` reaches).
#[test]
fn shimmer_not_double_counted_in_namespace_eval_body() {
    crate::install_surfaces();
    let src = "namespace eval ns {\n    set x hello\n    incr x\n}\n";
    let cu = CompilationUnit::build_for(src, registry().facts(), false);
    let diags = run_all_checks(&cu, registry().facts(), None);
    let s100: Vec<_> = diags.iter().filter(|d| d.code.as_str() == "S100").collect();
    assert_eq!(s100.len(), 1, "expected exactly one S100, got {s100:?}");
}

#[test]
fn shimmer_not_double_counted_in_tcloo_method_body() {
    crate::install_surfaces();
    let src = "oo::class create C {\n    method m {} {\n        ::set x hello\n        ::incr x\n    }\n}\n";
    let cu = CompilationUnit::build_for(src, registry().facts(), false);
    let diags = run_all_checks(&cu, registry().facts(), None);
    let s100: Vec<_> = diags.iter().filter(|d| d.code.as_str() == "S100").collect();
    assert_eq!(s100.len(), 1, "expected exactly one S100, got {s100:?}");
}

#[test]
fn shimmer_s100_is_info_s101_is_warning() {
    crate::install_surfaces();
    // S100 — a single shimmer outside any loop is informational.
    let cu = CompilationUnit::build_for("set x \"hello\"\nincr x", registry().facts(), false);
    let diags = run_all_checks(&cu, registry().facts(), None);
    let s100 = diags
        .iter()
        .find(|d| d.code == DiagCode::S100)
        .expect("expected an S100 shimmer");
    assert_eq!(s100.severity, Severity::Info, "S100 must be Info: {s100:?}");
    assert_eq!(s100.severity.as_str(), "info");

    // An unknown iterable does not establish its elements' object class.
    // Preserve the original source as a representation-withdrawal control.
    let cu = CompilationUnit::build_for(
        "proc f {l} {\n  foreach x $l {\n    set y [expr {$x + 1}]\n  }\n}\n",
        registry().facts(),
        false,
    );
    let diags = run_all_checks(&cu, registry().facts(), None);
    assert!(diags.iter().all(|diag| diag.code != DiagCode::S101));

    // Each reached iteration constructs a List before numeric conversion.
    // All five C releases and current Jim observe List -> Int on this path.
    let environment = tcl_registry::model::ingress::resolve_environment("tcl8.6");
    let native_registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let profile = environment.analyser_profile();
    let cu = CompilationUnit::build_for_profile(
        "proc f {item} {foreach i [list $item $item] {set x [list $i]; set y [expr {$x+1}]}}; f 7",
        native_registry.facts(),
        false,
        profile,
    );
    let diags = run_all_checks(&cu, native_registry.facts(), Some(profile));
    let s101 = diags
        .iter()
        .find(|d| d.code == DiagCode::S101)
        .expect("expected an S101 shimmer");
    assert_eq!(
        s101.severity,
        Severity::Warning,
        "S101 must be Warning: {s101:?}"
    );
}

/// (TN control) The same method body, minus `my variable`, still fires
/// S100/S101 — proves the guard above is keyed on the scope-alias link,
/// not a blanket regression of `incr`-on-String detection inside methods.
#[test]
fn shimmer_still_fires_in_tcloo_method_without_my_variable() {
    crate::install_surfaces();
    let src = "oo::class create Counter {\n    method bump {} {\n        ::set count hello\n        ::incr count\n    }\n}\n";
    let cu = CompilationUnit::build_for(src, registry().facts(), false);
    let diags = run_all_checks(&cu, registry().facts(), None);
    let shimmer: Vec<_> = diags
        .iter()
        .filter(|d| matches!(d.code.as_str(), "S100" | "S101"))
        .collect();
    assert!(
        !shimmer.is_empty(),
        "expected a shimmer for the untraced-and-unlinked case: {diags:?}"
    );
}

fn loop_variable_shimmers(release: &str, src: &str) -> Vec<String> {
    let environment = tcl_registry::model::ingress::resolve_environment(release);
    let registry = tcl_registry::model::ingress::static_context_for(release).commands();
    let profile = environment.analyser_profile();
    let cu = CompilationUnit::build_for_profile(src, registry.facts(), false, profile);
    run_all_checks(&cu, registry.facts(), Some(profile))
        .into_iter()
        .filter(|d| matches!(d.code, DiagCode::S100 | DiagCode::S101 | DiagCode::S102))
        .map(|d| d.message.clone())
        .collect()
}

/// A loop variable rebound by a later `foreach`, or iterating integer indices,
/// converts nothing: each iteration overwrites it before any read (#2580,
/// #2582), and `lsort -indices` and `lseq` yield integers (#2581, #2583;
/// `lsearch -all` is plan item 600). A value read as two types is still reported.
#[test]
fn loop_variables_rebound_or_iterating_indices_do_not_shimmer_2580_2583() {
    crate::install_surfaces();
    let mut failures = Vec::new();
    for (release, src) in [
        (
            "tcl8.6",
            "for {set i 10} {$i > 0} {incr i -1} {}\nforeach i {a b} {}\n",
        ),
        (
            "tcl8.6",
            "proc q {} {\n  set i 0\n  while {$i < 3} {incr i}\n  foreach i {a b} {}\n}\n",
        ),
        (
            "tcl8.6",
            "proc p {l m} {\n  foreach x $l {\n    for {set i 0} {$i < 3} {incr i} {}\n    foreach i $m { puts $i }\n  }\n}\n",
        ),
        (
            "tcl8.6",
            "proc f {l} {\n  foreach i [lsort -indices $l] { lappend out [lindex $l $i] }\n  return $out\n}\n",
        ),
        (
            "tcl9.0",
            "proc a8 {n l} {\n  foreach i [lseq $n] { puts [lindex $l $i] }\n}\n",
        ),
    ] {
        let found = loop_variable_shimmers(release, src);
        if !found.is_empty() {
            failures.push(format!("{release}: {src}\n{found:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    let control = loop_variable_shimmers(
        "tcl8.6",
        "proc c {} {\n  for {set i 0} {$i < 3} {incr i} {\n    if {$i} { set v 1 } else { set v abc }\n    lindex {a b} $v\n  }\n}\n",
    );
    assert!(control.iter().any(|m| m.contains("'v'")), "{control:?}");
}

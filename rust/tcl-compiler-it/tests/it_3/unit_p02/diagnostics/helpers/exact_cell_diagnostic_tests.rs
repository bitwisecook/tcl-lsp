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

//! Moved from `tcl-compiler/src/analyser/diagnostics/helpers/exact_cell_diagnostic_tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use super::super::support::{code_spans, reports};
use std::sync::Arc;
use tcl_core_types::DiagCode;
use tcl_diagnostics::analyser::Analyser;
use tcl_model::input::ResolvedAnalysisInput;

/// The source text of every read-before-set report in `source`.
fn w210(source: &str) -> Vec<&str> {
    code_spans(source, "tcl8.6", DiagCode::W210)
}

#[test]
fn qualified_alias_tail_advice_uses_retained_context_over_catalogue_profile() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // This checks authored metadata availability and source-name suppression,
    // without claiming native namespace-link execution or cell identity.
    // `variable ns::tail` links the local `tail`, so reading it is not a
    // read-before-set; an authored replacement of `variable` links nothing.
    assert_eq!(
        w210("proc f {} {variable ns::tail; puts $tail}"),
        [] as [&str; 0]
    );
    assert_eq!(
        w210("proc f {} {variable unqualified; puts $unqualified}"),
        [] as [&str; 0]
    );
    assert_eq!(
        w210("proc variable args {}; proc f {} {variable ns::tail; puts $tail}"),
        ["$tail"],
        "an authored replacement cannot borrow namespace-variable metadata"
    );
}

#[test]
fn original_array_scalar_advice_does_not_revive_retired_roots_or_elements() {
    crate::install_surfaces();
    // A live array read as a scalar is a defined name (not a read-before-set);
    // once the array or the element is unset the read is reported again.
    assert_eq!(w210("proc f {} {set a(k) 1; set copy $a}"), [] as [&str; 0]);
    assert_eq!(w210("proc f {} {set a(k) 1; unset a; set copy $a}"), ["$a"]);
    assert!(w210("proc f {} {set a(k) 1; unset a(k); set copy $a(k)}").contains(&"$a(k)"));
}

#[test]
fn special_variable_advice_matches_its_original_output_word() {
    crate::install_surfaces();
    // `scan` stores into its output words: the special `::auto_path` is a
    // defined root name, and the plain `local` output is a local store whose
    // value nothing reads.
    let source = "proc f {} {scan {a b} {%s %s} local ::auto_path}";
    let unused = code_spans(source, "tcl8.6", DiagCode::W211);
    assert!(
        unused.iter().all(|span| *span != "::auto_path"),
        "{unused:?}"
    );
    assert_eq!(
        w210("proc f {} {scan {a b} {%s %s} local ::auto_path; puts $local}"),
        [] as [&str; 0]
    );
}

#[test]
fn materialized_suppression_keeps_original_aliases_and_literal_names() {
    crate::install_surfaces();
    // naming.diagnostic.original-materialized-write-footprint
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-materialized-write-footprint.md
    // The real diagnostic suppression consumer receives possible names,
    // never a Native write, successful evaluation or child argv receipt.
    for (source, silent) in [
        (
            "proc f {} {eval set {café(open} VALUE; puts ${café(open}}",
            true,
        ),
        (
            "interp alias {} emit {} eval set {$literal}; proc f {} {emit VALUE; puts ${$literal}}",
            true,
        ),
        (
            "rename set moved; interp alias {} write {} moved café; proc f {} {eval write VALUE; puts $café}",
            true,
        ),
        (
            "proc set args {}; proc f {} {eval set hidden VALUE; puts $hidden}",
            false,
        ),
    ] {
        assert_eq!(w210(source).is_empty(), silent, "{source}");
    }
}

#[test]
fn expression_suppression_uses_each_original_child_lookup_horizon() {
    crate::install_surfaces();
    // naming.diagnostic.original-materialized-write-footprint
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-materialized-write-footprint.md
    for (source, name) in [
        (
            "proc f {} {set result [expr {[catch {set {café(open} VALUE} status] || $status}]}; puts ${café(open}}",
            "café(open",
        ),
        (
            "interp alias {} assign {} set {$literal}; proc f {} {set result [expr {[assign VALUE]}]; puts ${$literal}}",
            "$literal",
        ),
        (
            "proc f {} {set result [expr {[set x VALUE] + [rename set replaced]}]; puts $x}",
            "x",
        ),
        (
            "proc f {} {if {[catch {set x VALUE} first]} {} elseif {[set y VALUE]} {}; puts $x}",
            "x",
        ),
        (
            "proc f {} {if {[catch {set x VALUE} first]} {} elseif {[set y VALUE]} {}; puts $y}",
            "y",
        ),
    ] {
        assert!(
            !w210(source).iter().any(|span| span.contains(name)),
            "{source}: {:?}",
            w210(source)
        );
    }
    let source = "proc catch args {}; proc f {} {set result [expr {[catch {set hidden VALUE} status]}]; puts $hidden}";
    assert!(
        w210(source).contains(&"$hidden"),
        "a known child replacement leaves the name unset"
    );
}

#[test]
fn materialized_suppression_refuses_missing_foreign_and_stale_source_input() {
    crate::install_surfaces();
    // naming.diagnostic.original-materialized-write-footprint
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-materialized-write-footprint.md
    let source = "proc f {} {eval set output VALUE; puts $output}";
    assert_eq!(w210(source), [] as [&str; 0]);
    // The same footprint under a different environment's availability is the
    // same read of the same written name.
    let foreign =
        tcl_registry::model::ingress::resolve_environment("tcl9.0").default_context_registry();
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        foreign,
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    let result = Analyser::new()
        .with_resolved_input(input)
        .analyse(source, "tcl");
    assert!(
        result
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != DiagCode::W210)
    );
}

#[test]
fn original_existence_guards_use_retained_availability_and_refuse_missing_foreign() {
    crate::install_surfaces();
    // naming.compiler.retained-existence-metadata
    // docs/design/analysis/name-resolution-proofs/retained-existence-metadata.md
    // Conditional branch advice only; no native query result or current contents proof.
    let source = "proc f {} {if {[info exists {scalar(open}]} {puts ${scalar(open}}}";
    let mut registry = tcl_registry::CommandRegistry::build_default();
    let info = registry.get("info").unwrap().clone();
    registry.insert(tcl_registry::CommandSpec {
        surface: registry.get("dict").unwrap().surface,
        ..info
    });
    let store = registry.snapshot().shared_registry();
    let reported = |environment: &str| {
        let profile = tcl_dialect::DialectProfile::find(environment).unwrap();
        let context = Arc::new(
            tcl_registry::model::ingress::static_context_for(environment)
                .with_command_store(Arc::clone(&store)),
        );
        let input = ResolvedAnalysisInput::new(
            profile,
            profile,
            context,
            tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        );
        Analyser::new()
            .with_resolved_input(input)
            .analyse(source, environment)
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == DiagCode::W210)
    };
    assert!(!reported("tcl9.0"), "the guard is retained under 9.0");
    assert!(
        reported("tcl8.4"),
        "the guard command is unavailable under 8.4"
    );
}

#[test]
fn original_read_killed_match_keeps_alias_cell_and_version() {
    crate::install_surfaces();
    // A read of the original name after its alias destroyed the cell is
    // reported at that read; an unrelated cell's read is not.
    let source = "proc f {} {set original 1; upvar 0 original linked; unset linked; catch {puts $original}; set unrelated 1; puts $unrelated}";
    assert_eq!(w210(source), ["$original"]);
}

#[test]
fn original_unhandled_missing_read_has_no_unentered_suffix_value_or_contents_receipt() {
    crate::install_surfaces();
    let source = "proc f {} {set original 1; upvar 0 original linked; unset linked; puts $original; set unrelated 1; puts $unrelated}";
    assert_eq!(w210(source), ["$original"]);
}

#[test]
fn destruction_versions_do_not_kill_a_prior_read_or_supply_a_stored_value() {
    crate::install_surfaces();
    let source = "proc f {} {set original 1; puts $original; upvar 0 original linked; unset linked; puts $original}";
    let spans = code_spans(source, "tcl8.6", DiagCode::W210);
    assert_eq!(spans, ["$original"], "only the read after the destruction");
    let report = crate::unit_support::builders::analyse(source, "tcl8.6")
        .diagnostics
        .into_iter()
        .find(|diagnostic| diagnostic.code == DiagCode::W210)
        .unwrap();
    assert_eq!(
        report.span.start() as usize,
        source.rfind("$original").unwrap(),
        "the earlier readable value is not the report"
    );
}

#[test]
fn original_read_occurrence_does_not_borrow_an_unknown_alias_cell() {
    crate::install_surfaces();
    // A written alias label cannot identify its dynamic target cell, so the
    // read through it is not reported as a read of either named local.
    let source = "proc f {which} {set a 1; set b 2; upvar 0 $which linked; puts $linked}";
    assert_eq!(w210(source), [] as [&str; 0]);
}

#[test]
fn killed_values_supersede_exists_guards_for_scalar_element_and_return() {
    crate::install_surfaces();
    for source in [
        "proc f {x} {if {[info exists x]} {unset x; puts $x}}",
        "proc f {flag x} {if {$flag && [info exists x]} {unset x}; puts $x}",
        "proc f {flag} {set a(k) 1; if {$flag && [info exists a(k)]} {unset a(k)}; puts $a(k)}",
        "proc f {x} {if {[info exists x]} {unset x; return $x}}",
        "proc f {flag x} {if {$flag && [info exists x]} {unset x}; return $x}",
    ] {
        let result = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
        assert!(
            result.diagnostics.iter().any(|diagnostic| {
                diagnostic.code == tcl_diagnostics::analyser::types::DiagCode::W210
            }),
            "{source}: {:?}",
            result.diagnostics
        );
    }
    for source in [
        "proc f {x} {if {[info exists x]} {puts $x}}",
        "proc f {x} {if {[info exists x]} {return $x}}",
        "proc f {} {set a(k) 1; if {[info exists a(k)]} {puts $a(k)}}",
    ] {
        let result = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
        assert!(
            result.diagnostics.iter().all(|diagnostic| {
                diagnostic.code != tcl_diagnostics::analyser::types::DiagCode::W210
            }),
            "{source}: {:?}",
            result.diagnostics
        );
    }
}

#[test]
fn namespace_read_advice_does_not_suppress_a_same_named_local() {
    crate::install_surfaces();
    let source = "proc reader {} {return $::counter}\nproc local {} {set counter FIRST; set counter SECOND}\n";
    let result = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
    assert!(
        result.diagnostics.iter().any(|diagnostic| {
            diagnostic.code == tcl_diagnostics::analyser::types::DiagCode::W211
                && diagnostic.message.contains("counter")
        }),
        "{:?}",
        result.diagnostics
    );
}

#[test]
fn safe_initialiser_does_not_exempt_its_substituted_operand() {
    crate::install_surfaces();
    for (source, missing) in [
        ("proc f {} {lappend x item; puts $x}", false),
        ("proc f {} {lappend x $x; puts $x}", true),
    ] {
        let result = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
        assert_eq!(
            result.diagnostics.iter().any(|diagnostic| {
                diagnostic.code == tcl_diagnostics::analyser::types::DiagCode::W210
            }),
            missing,
            "{source}: {:?}",
            result.diagnostics
        );
    }
}

#[test]
fn root_special_writes_do_not_suppress_same_named_locals() {
    crate::install_surfaces();
    for (source, unused) in [
        ("proc f {} {set auto_path VALUE}", true),
        ("proc f {} {set ::auto_path VALUE}", false),
        ("proc f {} {global auto_path; set auto_path VALUE}", false),
    ] {
        let result = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
        assert_eq!(
            result.diagnostics.iter().any(|diagnostic| {
                diagnostic.code == tcl_diagnostics::analyser::types::DiagCode::W211
            }),
            unused,
            "{source}: {:?}",
            result.diagnostics
        );
    }
}

#[test]
fn procedure_namespace_effects_require_original_selected_cells() {
    crate::install_surfaces();
    let procs = "proc init {} {global counter; set counter 1}\nproc read {} {global counter; return $counter}\n";
    // A call to the procedure that writes the global makes the later
    // top-level read of it a defined name.
    assert!(!reports(
        &format!("{procs}init; read\nputs $counter"),
        "tcl8.6",
        DiagCode::W210
    ));
    // A procedure nothing calls writes nothing: tclsh8.4.20/8.6.18/9.0.4/
    // 9.1.0 `proc init {} {global counter; set counter 1}; puts $counter`
    // -> can't read "counter": no such variable.
    let deferred = Analyser::new().analyse(&format!("{procs}puts $counter\n"), "tcl8.6");
    assert!(
        deferred
            .diagnostics
            .iter()
            .any(|d| d.code.to_string() == "W210" && d.message.contains("counter")),
        "source declaration metadata cannot establish normal namespace writes: {:?}",
        deferred.diagnostics
    );
    // An authored `global` is not the namespace link.
    let replaced = "rename global native_global\nproc global args {}\nproc init {} {global counter; set counter 1}\ninit; puts $counter";
    assert!(reports(replaced, "tcl8.6", DiagCode::W210));
}

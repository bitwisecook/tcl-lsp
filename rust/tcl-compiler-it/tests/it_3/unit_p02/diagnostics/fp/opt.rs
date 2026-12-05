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

//! Moved from `tcl-compiler/src/analyser/diagnostics/fp/opt.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

//! OPT family — optimisation / codegen quick-fix false-positive catalogue.
//!
//! Covers codes O106, O109, O110, O114, O116, O120, O126 (and related analyser
//! codes W211/W220 where they overlap with the optimiser surface).

use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::optimiser::manager::{apply_optimisations, optimise_with_dialect};
use tcl_diagnostics::compiler_checks::run_all_checks;
use tcl_registry::model::ingress::static_context_for;

use super::D;

/// True if any optimisation with `code` fires on `src` under `dialect`.
fn opt_fires(src: &str, dialect: &str, code: &str) -> bool {
    let registry = static_context_for(dialect).commands();
    let d = (!dialect.is_empty())
        .then(|| tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile());
    optimise_with_dialect(src, registry.facts(), d)
        .iter()
        .any(|o| o.code.as_str() == code)
}

/// Apply all optimisations and return the rewritten source.
fn optimised(src: &str, dialect: &str) -> String {
    let registry = static_context_for(dialect).commands();
    let d = (!dialect.is_empty())
        .then(|| tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile());
    apply_optimisations(src, &optimise_with_dialect(src, registry.facts(), d))
}

/// Collect `(code, replacement)` pairs from the optimiser for `src`.
fn opt_rewrites(src: &str, dialect: &str) -> Vec<(String, String)> {
    let registry = static_context_for(dialect).commands();
    let d = (!dialect.is_empty())
        .then(|| tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile());
    optimise_with_dialect(src, registry.facts(), d)
        .into_iter()
        .map(|o| (o.code.as_str().to_owned(), o.replacement.clone()))
        .collect()
}

/// Diagnostic codes from the compiler-checks pass (the LICM / GVN / reachability
/// surface). O106/O107 are *diagnostics*, not rewrites, so they flow through
/// `run_all_checks` rather than the optimiser rewrite manager — this helper is
/// the right probe for those codes.
fn check_codes(src: &str, dialect: &str) -> Vec<String> {
    let registry = static_context_for(dialect).commands();
    let d = (!dialect.is_empty())
        .then(|| tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile());
    let cu = CompilationUnit::build_for(src, registry.facts(), false);
    run_all_checks(&cu, registry.facts(), d)
        .iter()
        .map(|d| d.code.to_string())
        .collect()
}

/// True if `code` appears in the compiler-checks diagnostic set for `src`.
fn check_fires(src: &str, dialect: &str, code: &str) -> bool {
    check_codes(src, dialect).iter().any(|c| c == code)
}

/// The `code` rewrite of `source` is an edit, and applying it leaves
/// `expected` in the text.
fn assert_expression_rewrite_is_applied(source: &str, code: &str, expected: &str) {
    let registry = static_context_for(D).commands();
    let dialect = Some(tcl_registry::model::ingress::resolve_environment(D).analyser_profile());
    let edits = optimise_with_dialect(source, registry.facts(), dialect)
        .into_iter()
        .filter(|candidate| candidate.code.as_str() == code && !candidate.hint_only)
        .collect::<Vec<_>>();
    assert!(!edits.is_empty(), "no {code} edit for {source}");
    let rewritten = apply_optimisations(source, &edits);
    assert!(rewritten.contains(expected), "{rewritten}");
}

// FP-OPT-01 — O110 InstCombine: whitespace-only / paren-preservation / commutative reorder

const FP_OPT_01_REPRO_WHITESPACE: &str = "set x [expr { $a + $b }]\n";
const FP_OPT_01_REPRO_PAREN: &str = "set x [expr {($a << 1) & 0xff}]\n";
const FP_OPT_01_REPRO_REORDER: &str = "set x [expr {2 + $a}]\n";

#[test]
fn fp_opt_01_whitespace_only_no_o110() {
    crate::install_surfaces();
    // FP-OPT-01: decorative whitespace in expr must NOT fire O110.
    assert!(
        !opt_fires(FP_OPT_01_REPRO_WHITESPACE, D, "O110"),
        "FP-OPT-01: whitespace-only expr must not fire O110; rewrites={:?}",
        opt_rewrites(FP_OPT_01_REPRO_WHITESPACE, D)
    );
}

#[test]
fn fp_opt_01_branch_folding_whitespace_no_o110() {
    crate::install_surfaces();
    // FP-OPT-01: branch-folding whitespace churn must NOT fire O110.
    let src = "if {$x<0} { puts negative }\n";
    assert!(
        !opt_fires(src, D, "O110"),
        "FP-OPT-01: branch-fold whitespace must not fire O110; rewrites={:?}",
        opt_rewrites(src, D)
    );
}

#[test]
fn fp_opt_01_paren_preserved_no_o110() {
    crate::install_surfaces();
    // FP-OPT-01: mixed bitwise/shift keeps parens per CERT EXP00-C; must NOT fire O110.
    assert!(
        !opt_fires(FP_OPT_01_REPRO_PAREN, D, "O110"),
        "FP-OPT-01: paren-preserved bitwise expr must not fire O110; rewrites={:?}",
        opt_rewrites(FP_OPT_01_REPRO_PAREN, D)
    );
}

#[test]
fn fp_opt_01_commutative_reorder_no_o110() {
    crate::install_surfaces();
    // FP-OPT-01: commutative reorder without a real fold must NOT fire O110.
    assert!(
        !opt_fires(FP_OPT_01_REPRO_REORDER, D, "O110"),
        "FP-OPT-01: commutative-reorder-only must not fire O110; rewrites={:?}",
        opt_rewrites(FP_OPT_01_REPRO_REORDER, D)
    );
}

#[test]
fn fp_opt_01_genuine_simplification_still_fires() {
    crate::install_surfaces();
    // An integer plus zero is that integer: tclsh 8.6.18 prints 0, 1, 2 for
    // this script and for the same script with `expr {$i}`.
    let src = "proc f {n} {\n  for {set i 0} {$i < $n} {incr i} {\n    set y [expr {$i + 0}]\n    puts $y\n  }\n}\nf 3\n";
    assert!(
        opt_fires(src, D, "O110"),
        "FP-OPT-01 TP: identity simplification on INT loop counter must fire O110; rewrites={:?}",
        opt_rewrites(src, D)
    );
    assert_expression_rewrite_is_applied(src, "O110", "set y [expr {$i}]");
}

// FP-OPT-02 — O116 fold-const-list-command: empty [list] folds to {}, not ""

const FP_OPT_02_REPRO: &str = "set x [list]\nlappend x a\nputs $x\n";

#[test]
fn fp_opt_02_empty_list_quick_fix_uses_braces() {
    crate::install_surfaces();
    // FP-OPT-02: O116 on `[list]` must propose replacement "{}" (canonical empty-list literal).
    let registry = static_context_for(D).commands();
    let d = Some(tcl_registry::model::ingress::resolve_environment(D).analyser_profile());
    let opts = optimise_with_dialect(FP_OPT_02_REPRO, registry.facts(), d);
    let o116: Vec<_> = opts.iter().filter(|o| o.code.as_str() == "O116").collect();
    assert!(
        !o116.is_empty(),
        "FP-OPT-02: O116 must fire on `set x [list]`; rewrites={:?}",
        opt_rewrites(FP_OPT_02_REPRO, D)
    );
    for o in &o116 {
        assert_eq!(
            o.replacement, "{}",
            "FP-OPT-02: O116 replacement must be canonical empty-list literal `{{}}`; got {:?}",
            o.replacement
        );
    }
}

// FP-OPT-03 — O106 LICM purity: outer-pure / inner-impure expression NOT hoistable

const FP_OPT_03_REPRO: &str = "\
proc f {} {
    for {set i 0} {$i < 10} {incr i} {
        set s [format %04d [incr testnum]]
    }
    return $s
}
";

#[test]
fn fp_opt_03_inner_impure_blocks_licm() {
    crate::install_surfaces();
    // FP-OPT-03: LICM must NOT hoist [format %04d [incr testnum]] — inner impure.
    // O106 is a *diagnostic* (find_loop_invariants), so probe the compiler-checks
    // surface, not the rewrite manager.
    assert!(
        !check_fires(FP_OPT_03_REPRO, D, "O106"),
        "FP-OPT-03: inner-impure expression must block LICM O106; codes={:?}",
        check_codes(FP_OPT_03_REPRO, D)
    );
}

#[test]
fn fp_opt_03_outer_pure_inner_pure_abstains_in_a_procedure_body() {
    crate::install_surfaces();
    // Loop-invariance consults the same dispatch-stability proof as reuse
    // (`find_loop_invariants_for_function`). Hoisting a call out of a loop
    // changes how many times it is dispatched, and a caller can install an
    // execution trace on `format` before invoking this procedure, so a
    // name-based purity rule ("`format` is pure") is unsound. A procedure body
    // carries the `UnknownWorld` entry contract, so no proof succeeds inside
    // one and the pass abstains. Firing here would need an entry contract for
    // procedure bodies derived from workspace, package and sourced-file facts.
    let src = "\
proc f {} {
    set k 42
    for {set i 0} {$i < 10} {incr i} {
        set s [format %04d [expr {$k + 1}]]
    }
    return $s
}
";
    assert!(
        !check_fires(src, D, "O106"),
        "a procedure body cannot prove dispatch stability, so O106 must abstain; codes={:?}",
        check_codes(src, D)
    );
}

// FP-OPT-04 — O109/O126 dead-store / unused via call-by-name suppression

const FP_OPT_04_REPRO: &str = "\
proc asnPeekTag {data {tag tag} {type type}} {
    upvar 1 $tag tagOut $type typeOut
    set tagOut 0
    set typeOut 0
    return [string length $data]
}
proc decode {data} {
    asnPeekTag $data tag type
    return [list $tag $type]
}
";

#[test]
fn fp_opt_04_call_by_name_suppresses_dead_store() {
    crate::install_surfaces();
    // FP-OPT-04: call-by-name upvar idiom must suppress O109/O126 on tag/type in decode.
    // Check optimiser codes (O109, O126) — the analyser W211/W220 are not in opt surface.
    let registry = static_context_for(D).commands();
    let d = Some(tcl_registry::model::ingress::resolve_environment(D).analyser_profile());
    let opts = optimise_with_dialect(FP_OPT_04_REPRO, registry.facts(), d);
    let relevant: Vec<_> = opts
        .iter()
        .filter(|o| {
            let code = o.code.as_str();
            (code == "O109" || code == "O126")
                && (o.message.contains("'tag'") || o.message.contains("'type'"))
        })
        .collect();
    assert!(
        relevant.is_empty(),
        "FP-OPT-04: call-by-name suppression should silence O109/O126 on tag/type; got {relevant:?}"
    );
}

#[test]
fn fp_opt_04_genuine_dead_store_still_fires() {
    crate::install_surfaces();
    // TP control: a write with no callee using-by-name still fires O109 or O126.
    let src = "\
proc f {} {
    set x 1
    set x 2
    return $x
}
";
    let registry = static_context_for(D).commands();
    let d = Some(tcl_registry::model::ingress::resolve_environment(D).analyser_profile());
    let opts = optimise_with_dialect(src, registry.facts(), d);
    let fires = opts
        .iter()
        .any(|o| matches!(o.code.as_str(), "O109" | "O126"));
    assert!(
        fires,
        "FP-OPT-04 TP: genuine dead store must still fire O109/O126; rewrites={:?}",
        opt_rewrites(src, D)
    );
}

// FP-OPT-05 — O126 must NOT delete an RHS with observable side effects

const FP_OPT_05_REPRO: &str = "proc f {} { set unused [puts side]; puts done }";

#[test]
fn fp_opt_05_o126_preserves_puts_side_effect() {
    crate::install_surfaces();
    // FP-OPT-05: O126 must NOT fire on `set unused [puts side]` — puts is impure.
    assert!(
        !opt_fires(FP_OPT_05_REPRO, D, "O126"),
        "FP-OPT-05: O126 must NOT delete a [puts X] RHS (would lose side effect); rewrites={:?}",
        opt_rewrites(FP_OPT_05_REPRO, D)
    );
}

#[test]
fn fp_opt_05_o126_pure_rhs_still_fires() {
    crate::install_surfaces();
    // TP control: pure RHS [list 1 2 3] IS safe to delete; O126 must fire.
    let src = "proc f {} { set unused [list 1 2 3]; puts done }";
    assert!(
        opt_fires(src, D, "O126"),
        "FP-OPT-05 TP: O126 must fire when RHS is pure (list); rewrites={:?}",
        opt_rewrites(src, D)
    );
}

// FP-OPT-06 — O100/O109/O127: cmd-sub writes are SSA kills

const FP_OPT_06_REPRO: &str = "proc f {} { set x a; set y [append x b]; puts $x; puts $y }";

#[test]
fn fp_opt_06_o100_does_not_propagate_past_cmd_sub_write() {
    crate::install_surfaces();
    // FP-OPT-06: [append x b] mutates x; optimiser must NOT propagate stale "a" into puts $x,
    // but the value the append left, "ab", is what both reads hold.
    let opt_src = optimised(FP_OPT_06_REPRO, D);
    assert!(
        !opt_src.contains("puts a;") && !opt_src.contains("puts a }"),
        "FP-OPT-06: O100 must NOT propagate stale value past [append x b]; got: {:?}",
        opt_src.trim()
    );
    assert!(
        opt_src.contains("puts ab; puts ab"),
        "FP-OPT-06: O100 forwards what [append x b] left; got: {:?}",
        opt_src.trim()
    );
}

// FP-OPT-07 — a pure user proc's call is folded, not deleted: purity says the
// call changes nothing, not that it completes, and a store whose value raises
// is never dead. `add x 1` raises "can't use non-numeric string as operand of
// +" under tclsh 8.4 to 9.1, so O126 deleting `set unused [add x 1]` let the
// procedure run on; `add 1 2` completes, and O103 folds it to `3`.

const FP_OPT_07_REPRO: &str =
    "proc add {a b} { expr {$a + $b} }\nproc f {} { set unused [add 1 2]; puts done }";

#[test]
fn fp_opt_07_pure_user_proc_rhs_is_folded_not_deleted() {
    crate::install_surfaces();
    assert!(
        opt_fires(FP_OPT_07_REPRO, D, "O103") && !opt_fires(FP_OPT_07_REPRO, D, "O126"),
        "FP-OPT-07: a pure user proc's call folds to its constant and its store stays; rewrites={:?}",
        opt_rewrites(FP_OPT_07_REPRO, D)
    );
    let raising =
        "proc add {a b} { expr {$a + $b} }\nproc f {} { set unused [add x 1]; puts done }";
    assert!(
        !opt_fires(raising, D, "O126"),
        "FP-OPT-07: `add x 1` raises, so its store is not dead; rewrites={:?}",
        opt_rewrites(raising, D)
    );
}

#[test]
fn fp_opt_07_impure_user_proc_rhs_preserved() {
    crate::install_surfaces();
    // TN control: impure user proc RHS must NOT be deleted by O126.
    let src =
        "proc shout {x} { puts $x; expr {$x + 1} }\nproc f {} { set unused [shout 1]; puts done }";
    assert!(
        !opt_fires(src, D, "O126"),
        "FP-OPT-07 TN: impure user-proc RHS must NOT be deleted by O126; rewrites={:?}",
        opt_rewrites(src, D)
    );
}

// FP-OPT-08 — O109/O126 overlap filter: segment_commands + EXPR/BODY descent

const FP_OPT_08_REPRO: &str = "\
proc f {} {
    set a 1
    set b 0
    if {$a} {
        if {$b} { puts X }
    }
}
";

#[test]
fn fp_opt_08_nested_if_constant_chain_does_not_delete_inner_var() {
    crate::install_surfaces();
    // FP-OPT-08: overlap filter must NOT delete `set b 0` when $b survives in EXPR context.
    let opt_src = optimised(FP_OPT_08_REPRO, D);
    // If $b is still referenced in optimised source, set b 0 must survive.
    if opt_src.contains("$b") {
        assert!(
            opt_src.contains("set b 0") || opt_src.contains("set b {0}"),
            "FP-OPT-08: O109/O126 must not delete 'set b 0' when $b survives; got: {opt_src:?}"
        );
    }
}

#[test]
fn fp_opt_08_unrelated_set_still_eligible_for_o126() {
    crate::install_surfaces();
    // TN control: unreferenced 'set unused 42' must still be eligible for O126.
    let src = "proc f {} { set unused 42; puts done }";
    assert!(
        opt_fires(src, D, "O126"),
        "FP-OPT-08 TN: unreferenced 'set unused 42' must still fire O126; rewrites={:?}",
        opt_rewrites(src, D)
    );
}

// FP-OPT-09 — O110 identity/annihilator rewrites must preserve coercion semantics

const FP_OPT_09_TP_REPRO: &str = "proc f {x} {\n  puts [expr {$x + 0}]\n}\nf abc\n";
const FP_OPT_09_TN_REPRO: &str = "proc f {} {\n  for {set i 0} {$i < 3} {incr i} {\n    set y [expr {$i + 0}]\n    puts $y\n  }\n}\nf\n";

#[test]
fn fp_opt_09_unknown_type_param_blocks_identity_rewrite() {
    crate::install_surfaces();
    // FP-OPT-09: $x + 0 on unknown-type param must NOT be rewritten to $x (hides coercion error).
    // Both the code check and the replacement check.
    let registry = static_context_for(D).commands();
    let d = Some(tcl_registry::model::ingress::resolve_environment(D).analyser_profile());
    let opts = optimise_with_dialect(FP_OPT_09_TP_REPRO, registry.facts(), d);
    // No O110 at all is fine; but if O110 fires it must not drop "+ 0".
    let unsound_o110: Vec<_> = opts
        .iter()
        .filter(|o| {
            o.code.as_str() == "O110"
                && !o.replacement.contains("+ 0")
                && o.replacement.contains("$x")
        })
        .collect();
    assert!(
        unsound_o110.is_empty(),
        "FP-OPT-09: unsound O110 drop of `$x + 0` on unknown-type param; got {unsound_o110:?}"
    );
    // The diagnostic surface should also be quiet on O110.
    assert!(
        !opt_fires(FP_OPT_09_TP_REPRO, D, "O110"),
        "FP-OPT-09: O110 must NOT fire on unknown-type param $x + 0; rewrites={:?}",
        opt_rewrites(FP_OPT_09_TP_REPRO, D)
    );
}

#[test]
fn fp_opt_09_provably_numeric_var_still_fires() {
    crate::install_surfaces();
    // The operand is typed an integer, so the identity holds for every value
    // it can have (tclsh 8.6.18: same output with and without the `+ 0`).
    assert!(
        opt_fires(FP_OPT_09_TN_REPRO, D, "O110"),
        "FP-OPT-09 TN: provably-numeric identity simplification must fire O110; rewrites={:?}",
        opt_rewrites(FP_OPT_09_TN_REPRO, D)
    );
    assert_expression_rewrite_is_applied(FP_OPT_09_TN_REPRO, "O110", "[expr {$");
}

// FP-OPT-10 — set x [expr {$x + N}] -> incr x N requires proof x is INT

const FP_OPT_10_TP_REPRO: &str = "proc foo {x} {\n  set x [expr {$x + 1}]\n  puts $x\n}\nfoo 1.5\n";
const FP_OPT_10_TN_REPRO: &str = "proc foo {n} {\n  for {set x 0} {$x < $n} {incr x} {\n    set x [expr {$x + 1}]\n    puts $x\n  }\n}\nfoo 3\n";

#[test]
fn fp_opt_10_unknown_type_param_blocks_incr_rewrite() {
    crate::install_surfaces();
    // FP-OPT-10: set x [expr {$x + 1}] on unknown-type param must NOT rewrite to incr x.
    assert!(
        !opt_fires(FP_OPT_10_TP_REPRO, D, "O114"),
        "FP-OPT-10: unsound O114 rewrite on unknown-type param; rewrites={:?}",
        opt_rewrites(FP_OPT_10_TP_REPRO, D)
    );
}

#[test]
fn fp_opt_10_provably_int_var_still_fires() {
    crate::install_surfaces();
    // TN: set x [expr {$x + 1}] inside a for-loop where x is SCCP-typed INT must fire O114.
    assert!(
        opt_fires(FP_OPT_10_TN_REPRO, D, "O114"),
        "FP-OPT-10 TN: provably-INT incr-idiom rewrite must fire O114; rewrites={:?}",
        opt_rewrites(FP_OPT_10_TN_REPRO, D)
    );
}

// FP-OPT-11 — O120 ==/!= -> eq/ne requires at-least-one provably-non-numeric operand

const FP_OPT_11_TP_REPRO: &str = "proc f {raw} {\n    set a [string trim $raw]\n    if {$a == \"1\"} { puts yes } else { puts no }\n}\n";
const FP_OPT_11_TN_REPRO: &str = "proc f {raw} {\n    set a [string trim $raw]\n    if {$a == \"hello\"} { puts yes } else { puts no }\n}\n";

#[test]
fn fp_opt_11_numeric_like_literal_string_typed_var_no_rewrite() {
    crate::install_surfaces();
    // FP-OPT-11: STRING-typed $a + numeric-looking literal "1" must NOT rewrite to eq.
    assert!(
        !opt_fires(FP_OPT_11_TP_REPRO, D, "O120"),
        "FP-OPT-11: unsound O120 rewrite when neither operand provably non-numeric; rewrites={:?}",
        opt_rewrites(FP_OPT_11_TP_REPRO, D)
    );
}

#[test]
fn fp_opt_11_non_numeric_literal_still_rewrites() {
    crate::install_surfaces();
    // `hello` is no number, so `==` compares strings exactly as `eq` does.
    // tclsh 8.6.18 and 9.0.4 give the same result or the same error for
    // `$a == "hello"` and `$a eq "hello"` over integers, doubles, `NaN`,
    // words, boolean words and the empty string.
    assert!(
        opt_fires(FP_OPT_11_TN_REPRO, D, "O120"),
        "FP-OPT-11 TN: sound O120 rewrite (non-numeric literal) must fire; rewrites={:?}",
        opt_rewrites(FP_OPT_11_TN_REPRO, D)
    );
    assert_expression_rewrite_is_applied(FP_OPT_11_TN_REPRO, "O120", "$a eq \"hello\"");
}

#[test]
fn string_comparison_rewrite_requires_the_actual_numeric_producer() {
    crate::install_surfaces();
    // The argument is unknown: with `f 7` the call's constant reaches the
    // body and the whole condition folds before any comparison rewrite.
    let source = "proc f {raw} {set a [expr {$raw + 0}]; if {$a == \"hello\"} {puts yes} else {puts no}}\nf [gets stdin]\n";
    let registry = static_context_for(D).commands();
    let dialect = Some(tcl_registry::model::ingress::resolve_environment(D).analyser_profile());
    let optimisations = optimise_with_dialect(source, registry.facts(), dialect);
    let edits = optimisations
        .iter()
        .filter(|candidate| candidate.code.as_str() == "O120" && !candidate.hint_only)
        .cloned()
        .collect::<Vec<_>>();
    assert!(!edits.is_empty(), "{optimisations:?}");
    let rewritten = apply_optimisations(source, &edits);
    assert!(rewritten.contains("$a eq \"hello\""), "{rewritten}");
}

#[test]
fn numeric_comparison_rewrite_declines_under_jim_and_for_a_numeric_literal() {
    crate::install_surfaces();
    // Jim's numeric comparison rewrites its operand's string, and `07` is a
    // number under 8.6, so `==` there is not a string comparison.
    for (profile, source) in [
        (
            "jim",
            "proc f {raw} {set a [expr {$raw+0}]; if {$a == \"hello\"} {puts yes}}; f 7",
        ),
        (
            D,
            "proc f {raw} {set a [expr {$raw+0}]; if {$a == \"07\"} {puts yes}}; f 7",
        ),
    ] {
        let environment = tcl_registry::model::ingress::resolve_environment(profile);
        let context = environment.default_context_registry();
        let optimisations = optimise_with_dialect(
            source,
            context.commands().facts(),
            Some(environment.analyser_profile()),
        );
        assert!(
            optimisations
                .iter()
                .all(|candidate| { candidate.code.as_str() != "O120" || candidate.hint_only }),
            "{profile}: {source}: {optimisations:?}"
        );
    }
}

// FP-OPT-12 — TclOO method purity wired into O126

#[test]
fn fp_opt_12_pure_user_proc_via_my_dispatch_handled_at_word_level() {
    crate::install_surfaces();
    // Purity is no proof that the call completes (FP-OPT-07), but the summary
    // proves `return 42` completes whatever the call is given, so the call
    // cannot raise and its unused store goes (tclsh 8.4 to 9.1 print
    // `done` with and without it).
    let src = "proc pure_helper {} { return 42 }\nproc m {} {\n    set unused [pure_helper]\n    puts done\n}\n";
    assert!(
        opt_fires(src, D, "O126"),
        "FP-OPT-12: a pure, completing user proc's unused store goes; rewrites={:?}",
        opt_rewrites(src, D)
    );
}

#[test]
fn fp_opt_12_impure_user_proc_still_blocks() {
    crate::install_surfaces();
    // TN control: impure user proc RHS in unused assignment must NOT fire O126.
    let src = "proc impure_helper {} { puts side; return 0 }\nproc m {} {\n    set unused [impure_helper]\n    puts done\n}\n";
    assert!(
        !opt_fires(src, D, "O126"),
        "FP-OPT-12 TN: impure-user-proc RHS must NOT fire O126; rewrites={:?}",
        opt_rewrites(src, D)
    );
}

#[test]
fn fp_opt_12_runtime_selected_tcloo_method_rhs_not_deleted() {
    crate::install_surfaces();
    // Tcl 9.0.4 oracle: `my` is a relative command head and an object's
    // namespace may shadow it, so the optimiser cannot prove this dispatch.
    let src = "oo::class create C {\n    method pure_helper {} { ::return 42 }\n    method m {} {\n        ::set unused [my pure_helper]\n        ::puts done\n    }\n}\n";
    assert!(
        !opt_fires(src, D, "O126"),
        "FP-OPT-12: relative `my` dispatch must make O126 abstain; rewrites={:?}",
        opt_rewrites(src, D)
    );
}

#[test]
fn fp_opt_12_tcloo_impure_method_rhs_preserved() {
    crate::install_surfaces();
    // TN: impure TclOO method RHS must NOT fire O126.
    let src = "oo::class create C {\n    method impure_helper {} { puts hi; return 0 }\n    method m {} {\n        set unused [my impure_helper]\n        puts done\n    }\n}\n";
    assert!(
        !opt_fires(src, D, "O126"),
        "FP-OPT-12 TN: impure-method RHS must NOT fire O126; rewrites={:?}",
        opt_rewrites(src, D)
    );
}

#[test]
fn fp_opt_12_class_level_instance_var_write_not_deleted() {
    crate::install_surfaces();
    // A method that writes a class-level variable is not pure.
    let src = "oo::class create C {\n    variable counter\n    method bump {} { set counter [expr {$counter + 1}]; return $counter }\n    method m {} { set unused [my bump]; puts done }\n}\n";
    assert!(
        !opt_fires(src, D, "O126"),
        "FP-OPT-12: instance-var-mutating method must not be treated as pure; rewrites={:?}",
        opt_rewrites(src, D)
    );
}

#[test]
fn fp_opt_12_method_local_instance_var_write_not_deleted() {
    crate::install_surfaces();
    // A method-local counter write makes the method impure.
    let src = "oo::class create C {\n    method bump {} { variable counter; set counter 5; return $counter }\n    method m {} { set unused [my bump]; puts done }\n}\n";
    assert!(
        !opt_fires(src, D, "O126"),
        "FP-OPT-12: method-local instance-var write must not be treated as pure; rewrites={:?}",
        opt_rewrites(src, D)
    );
}

#[test]
fn fp_opt_12_array_element_instance_var_write_not_deleted() {
    crate::install_surfaces();
    // An array-element write of an instance variable makes the method impure.
    let src = "oo::class create C {\n    variable counter\n    method bump {} { set counter(0) 1 }\n    method m {} { set unused [my bump]; puts done }\n}\n";
    assert!(
        !opt_fires(src, D, "O126"),
        "FP-OPT-12: array-element instance-var write must not be treated as pure; rewrites={:?}",
        opt_rewrites(src, D)
    );
}

#[test]
fn fp_opt_12_runtime_selected_instance_var_reader_not_deleted() {
    crate::install_surfaces();
    // The callee body is pure, but Tcl 9.0.4 resolves the relative `my` head
    // at runtime, so that is insufficient proof for O126.
    let src = "oo::class create C {\n    variable counter\n    method get {} { ::return $counter }\n    method m {} { ::set unused [my get]; ::puts done }\n}\n";
    assert!(
        !opt_fires(src, D, "O126"),
        "FP-OPT-12: relative `my` dispatch must make O126 abstain; rewrites={:?}",
        opt_rewrites(src, D)
    );
}

#[test]
fn fp_opt_12_redefined_method_via_oo_define_not_pure() {
    crate::install_surfaces();
    // A method redefined by oo::define (pure -> impure) must not fire O126.
    let src = "oo::class create C {\n    method helper {} { return 42 }\n    method m {} { set unused [my helper]; puts done }\n}\noo::define C { method helper {} { puts side; return 42 } }\n";
    assert!(
        !opt_fires(src, D, "O126"),
        "FP-OPT-12: redefined method must not be treated as pure; rewrites={:?}",
        opt_rewrites(src, D)
    );
}

#[test]
fn fp_opt_12_duplicate_in_body_method_not_pure() {
    crate::install_surfaces();
    // A method listed twice in the same class body is conservatively impure.
    let src = "oo::class create C {\n    method helper {} { return 42 }\n    method helper {} { puts side; return 42 }\n    method m {} { set unused [my helper]; puts done }\n}\n";
    assert!(
        !opt_fires(src, D, "O126"),
        "FP-OPT-12: duplicate method definition must not be treated as pure; rewrites={:?}",
        opt_rewrites(src, D)
    );
}

#[test]
fn fp_opt_12_runtime_selected_oo_define_method_rhs_not_deleted() {
    crate::install_surfaces();
    // An `oo::define` method has the same Tcl 9.0.4 relative-head rule: bare
    // `my` is runtime-selected and cannot justify deleting its call.
    let src = "oo::class create C {}\noo::define C {\n    method pure_helper {} { ::return 42 }\n    method m {} {\n        ::set unused [my pure_helper]\n        ::puts done\n    }\n}\n";
    assert!(
        !opt_fires(src, D, "O126"),
        "FP-OPT-12: oo::define relative `my` dispatch must make O126 abstain; rewrites={:?}",
        opt_rewrites(src, D)
    );
}

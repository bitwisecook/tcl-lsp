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

//! Moved from `tcl-compiler/src/optimiser/structure_elimination.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p07-parent-use
use tcl_core_types::DiagCode; // p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_compiler::compilation_unit::CompilationUnit; // p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_compiler::optimiser::Optimisation; // p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_compiler::interprocedural::test_body_identity::fixture_id;
use tcl_compiler::optimiser::structure_elimination::*;
use tcl_compiler::ssa::SsaSourceView;
use tcl_registry::CommandRegistry;
use tcl_values::lattice::ConstValue;
use tcl_values::lattice::LatticeValue;

fn registry() -> CommandRegistry {
    CommandRegistry::build_default().project_for_profile(
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    )
}

fn run_pass(source: &str) -> Vec<Optimisation> {
    let registry = registry();
    let cu = CompilationUnit::build_for(source, registry.facts(), false);
    let profile = tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
    let mut ctx =
        crate::unit_p07::optimiser::pass_context::build_pass_context(&cu, &registry, Some(profile));
    run(&mut ctx, &cu);
    ctx.optimisations
}

/// The pass over `source` built for `dialect`, whose profile the
/// selection record of an opaque form needs: a unit built with none
/// resolves no command's selection.
fn run_pass_in(source: &str, dialect: &str) -> Vec<Optimisation> {
    let registry = tcl_registry::model::ingress::static_context_for(dialect).commands();
    let cu = CompilationUnit::build_for_dialect(source, registry.facts(), false, dialect);
    let profile = tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile();
    let mut ctx =
        crate::unit_p07::optimiser::pass_context::build_pass_context(&cu, registry, Some(profile));
    run(&mut ctx, &cu);
    ctx.optimisations
}
/// The one O112 the pass reports over `source` under `dialect`.
fn the_fold(source: &str, dialect: &str) -> Optimisation {
    let mut folds: Vec<Optimisation> = run_pass_in(source, dialect)
        .into_iter()
        .filter(|o| o.code == DiagCode::O112)
        .collect();
    assert_eq!(folds.len(), 1, "{dialect}: {source}\n{folds:#?}");
    folds.remove(0)
}

// end-to-end tests

#[test]
fn final_empty_completion_is_not_replaced_by_preceding_result() {
    crate::install_surfaces();
    for tail in [
        "if 0 {puts never}",
        "if 1 {}",
        "if 1 {# comment only}",
        "while 0 {}",
        "for {set i 7} 0 {} {}",
        "switch missing {match {puts never}}",
    ] {
        let source = format!("set previous 42\n{tail}");
        let opts = run_pass(&source);
        assert!(
            opts.iter().all(|opt| opt.code != DiagCode::O112),
            "final empty result must be retained: {source}, {opts:?}"
        );
    }
}

#[test]
fn nested_body_rewrite_preserves_child_closing_delimiter() {
    crate::install_surfaces();
    let opts = run_pass("if 1 {proc set {args} {return CUSTOM}}");
    let replacement = &opts
        .iter()
        .find(|opt| opt.code == DiagCode::O112)
        .expect("constant selected body")
        .replacement;
    assert_eq!(replacement, "proc set {args} {return CUSTOM}\n");
}

#[test]
fn constant_true_if_replaces_with_body() {
    crate::install_surfaces();
    let opts = run_pass("if {1} { puts hi } else { puts bye }");
    // Expect one O112 for the if; branch-folding is not run
    // in this test so no O101.
    assert!(
        opts.iter()
            .any(|o| o.code == DiagCode::O112 && o.message.starts_with("Eliminate constant if")),
        "expected an if-elimination O112, got {opts:?}",
    );
}

#[test]
fn constant_false_if_replaces_with_else() {
    crate::install_surfaces();
    let opts = run_pass("if {0} { puts hi } else { puts bye }");
    let opt = opts
        .iter()
        .find(|o| o.code == DiagCode::O112)
        .expect("expected an O112");
    assert!(opt.message.contains("all conditions false"));
}

#[test]
fn constant_false_if_without_else_is_deleted() {
    crate::install_surfaces();
    let opts = run_pass("if {0} { puts hi }\nputs done");
    let opt = opts
        .iter()
        .find(|o| o.code == DiagCode::O112)
        .expect("expected an O112");
    assert!(opt.message.contains("all conditions are always false"));
    assert_eq!(opt.replacement, "");
}

#[test]
fn while_false_is_dead_loop() {
    crate::install_surfaces();
    let opts = run_pass("while {0} { puts never }\nputs done");
    assert!(
        opts.iter()
            .any(|o| o.code == DiagCode::O112 && o.message.contains("dead while loop")),
        "expected a dead-while O112, got {opts:?}",
    );
}

#[test]
fn for_false_with_init_keeps_init() {
    crate::install_surfaces();
    let opts = run_pass("for {set i 0} {0} {incr i} { puts $i }\nputs done");
    let opt = opts
        .iter()
        .find(|o| o.code == DiagCode::O112)
        .expect("expected an O112");
    assert!(opt.message.contains("keep init"));
    assert!(opt.replacement.contains("set i 0"));
}

#[test]
fn for_false_without_init_is_dead() {
    crate::install_surfaces();
    let opts = run_pass("for {} {0} {} { puts $i }\nputs done");
    let opt = opts
        .iter()
        .find(|o| o.code == DiagCode::O112)
        .expect("expected an O112");
    assert!(opt.message.contains("dead for loop"));
    assert!(!opt.message.contains("keep init"));
    assert_eq!(opt.replacement, "");
}

#[test]
fn switch_literal_subject_matches_arm() {
    crate::install_surfaces();
    let opts = run_pass("switch foo { foo { puts one } bar { puts two } }");
    assert!(
        opts.iter().any(|o| o.code == DiagCode::O112
            && o.message
                .contains("subject 'foo' always matches pattern 'foo'")),
        "expected a switch-match O112, got {opts:?}",
    );
}

#[test]
fn switch_no_match_emits_default() {
    crate::install_surfaces();
    let opts = run_pass("switch baz { foo { puts one } bar { puts two } default { puts none } }");
    assert!(
        opts.iter()
            .any(|o| o.code == DiagCode::O112 && o.message.contains("keep default")),
        "expected a switch-no-match-with-default O112, got {opts:?}",
    );
}

#[test]
fn switch_no_match_no_default_emits_empty() {
    crate::install_surfaces();
    let opts = run_pass("switch baz { foo { puts one } bar { puts two } }\nputs done");
    assert!(
        opts.iter().any(|o| o.code == DiagCode::O112
            && o.message.contains("matches no pattern")
            && o.replacement.is_empty()),
        "expected a dead-switch O112, got {opts:?}",
    );
}

/// A `-regexp` switch over a constant subject folds: the selection is
/// the registry's, run through the regexp engine, where the pass had
/// bailed on the mode. tclsh 8.6 prints `ok` for the program.
#[test]
fn switch_regexp_mode_selects_through_the_owner() {
    crate::install_surfaces();
    let fold = the_fold("switch -regexp foo { ^foo$ { puts ok } }", "tcl8.6");
    assert_eq!(fold.replacement, " puts ok \n");
    assert!(fold.message.contains("always matches pattern '^foo$'"));
    // A following statement: a switch whose result the script returns
    // is not deleted.
    let none = the_fold(
        "switch -regexp foo { ^bar$ { puts ok } }\nputs done",
        "tcl8.6",
    );
    assert_eq!(none.replacement, "");
    assert!(none.message.contains("matches no pattern"));
}

/// Each opaque mode folds through its record: the arm the command
/// selects is the arm that stays. `-nocase` needs a release that has it,
/// so a profile naming none leaves it alone.
#[test]
fn opaque_modes_fold_to_the_arm_the_command_selects() {
    crate::install_surfaces();
    let cases = [
        (
            "switch -glob abc { a* {puts A} default {puts D} }",
            "puts A\n",
        ),
        (
            "switch -glob xyz { a* {puts A} default {puts D} }",
            "puts D\n",
        ),
        ("switch -regexp abc { ^b {puts B} c$ {puts C} }", "puts C\n"),
        (
            "switch -glob abc { a* - z* {puts B} default {puts D} }",
            "puts B\n",
        ),
        ("switch abc { abc - def - default {puts D} }", "puts D\n"),
    ];
    for (source, kept) in cases {
        for dialect in ["tcl8.6", "tcl9.0", "tcl"] {
            assert_eq!(
                the_fold(source, dialect).replacement,
                kept,
                "{dialect}: {source}"
            );
        }
    }
    let nocase = "switch -nocase ABC { abc {puts yes} default {puts no} }";
    for dialect in ["tcl8.6", "tcl9.0"] {
        assert_eq!(
            the_fold(nocase, dialect).replacement,
            "puts yes\n",
            "{dialect}"
        );
    }
    assert!(
        run_pass_in(nocase, "tcl")
            .iter()
            .all(|o| o.code != DiagCode::O112)
    );
}

/// A subject with several versions folds where the flow-insensitive
/// projection saw none: the record reads the version the statement reads.
#[test]
fn the_selection_reads_the_subject_at_the_statement() {
    crate::install_surfaces();
    let build = "set acc \"\"; append acc foo; append acc bar\n";
    for mode in ["", "-glob ", "-regexp ", "-nocase "] {
        let source = format!(
            "{build}switch {mode}-- $acc {{\n    baz     {{ puts never }}\n    default {{ puts always }}\n}}\n"
        );
        let fold = the_fold(&source, "tcl8.6");
        assert_eq!(fold.replacement, " puts always \n", "{source}");
    }
}

/// A finite-set subject folds only when every member runs the same
/// body; members that part leave the statement alone.
#[test]
fn a_finite_subject_folds_only_where_its_members_agree() {
    crate::install_surfaces();
    let choose = "if {$c} {set x a1} else {set x a2}\n";
    let agree = format!(
        "proc p {{c}} {{\n{choose}switch -glob -- $x {{a* {{puts A}} default {{puts D}}}}\n}}"
    );
    assert_eq!(the_fold(&agree, "tcl8.6").replacement, "puts A");
    let part = format!(
        "proc p {{c}} {{\n{choose}switch -glob -- $x {{a1 {{puts A}} default {{puts D}}}}\n}}"
    );
    assert!(
        run_pass_in(&part, "tcl8.6")
            .iter()
            .all(|o| o.code != DiagCode::O112),
        "members that select different bodies must not fold"
    );
    // Different patterns, one shared body through fall-through.
    let shared = format!(
        "proc p {{c}} {{\n{choose}switch -glob -- $x {{a1 - a2 {{puts S}} default {{puts D}}}}\n}}"
    );
    let fold = the_fold(&shared, "tcl8.6");
    assert_eq!(fold.replacement, "puts S");
    assert!(
        fold.message
            .contains("always runs the body of pattern 'a2'"),
        "{fold:?}"
    );
}

/// `case` reads its own contract: glob patterns, the `in` word skipped.
#[test]
fn case_folds_through_its_own_selection() {
    crate::install_surfaces();
    for clauses in [
        "in a* {puts yes} default {puts no}",
        "{a* {puts yes} default {puts no}}",
    ] {
        let source = format!("case abc {clauses}");
        for dialect in ["tcl8.4", "tcl8.6", "f5-irules"] {
            assert_eq!(
                the_fold(&source, dialect).replacement,
                "puts yes\n",
                "{dialect}: {source}"
            );
        }
        assert!(
            run_pass_in(&source, "tcl9.0")
                .iter()
                .all(|o| o.code != DiagCode::O112),
            "there is no `case` from 9.0"
        );
    }
}

/// A selection the owner declines is not made up here: a malformed
/// pattern, a quoted `-` body of the separate-words form where 9.1 reads
/// it two ways, a subject the lattice does not know, and a statement
/// with only a `default` arm, whose subject nothing states is read. The
/// clause-list form reads its elements by content on every path, so it
/// folds.
#[test]
fn a_declined_selection_leaves_the_switch_alone() {
    crate::install_surfaces();
    let quoted = "switch -glob -- abc a* \"-\" z* {puts B} default {puts D}";
    let list = "switch -glob abc { a* \"-\" z* {puts B} default {puts D} }";
    let declined = [
        (
            "switch -regexp abc { {[} {puts x} default {puts y} }",
            "tcl8.6",
        ),
        (quoted, "tcl9.1"),
        (quoted, "tcl"),
        (
            "proc p {s} { switch -glob -- $s { a* {puts A} default {puts D} } }",
            "tcl8.6",
        ),
        ("switch [gets stdin] {default {puts d}}", "tcl8.6"),
        ("switch $x {default {puts d}}", "tcl8.6"),
    ];
    for (source, dialect) in declined {
        assert!(
            run_pass_in(source, dialect)
                .iter()
                .all(|o| o.code != DiagCode::O112),
            "{dialect}: {source}"
        );
    }
    for dialect in ["tcl8.6", "tcl9.0"] {
        assert_eq!(
            the_fold(quoted, dialect).replacement,
            "puts B\n",
            "{dialect}"
        );
    }
    for dialect in ["tcl8.6", "tcl9.0", "tcl9.1", "tcl"] {
        assert_eq!(the_fold(list, dialect).replacement, "puts B\n", "{dialect}");
    }
}

/// O112 reads the words of a flattened `switch` by their values: each
/// program selects its `hit` arm whichever way its subject and pattern are
/// spelled, where the dispatch chain compared the subject's spelling to the
/// decoded pattern and kept the default. Each prints `hit` under tclsh 8.4
/// to 9.1.
#[test]
fn a_switch_is_selected_by_the_values_of_its_words() {
    crate::install_surfaces();
    let programs = [
        r#"switch -- a\nb {"a\nb" {puts hit} default {puts miss}}"#,
        r#"switch -exact -- "a\tb" {a\tb {puts hit} default {puts miss}}"#,
        r#"switch a\nb {"a\nb" {puts hit} default {puts miss}}"#,
        r#"switch "a\nb" {a\nb {puts hit} default {puts miss}}"#,
        r#"switch "a\tb" {a\tb {puts hit} default {puts miss}}"#,
        r#"switch a\tb {"a\tb" {puts hit} default {puts miss}}"#,
        r#"switch "a\\b" {{a\b} {puts hit} default {puts miss}}"#,
        r#"switch {a\b} {"a\\b" {puts hit} default {puts miss}}"#,
        "switch \"a\\nb\" {{a\nb} {puts hit} default {puts miss}}",
        "switch {a\nb} {\"a\\nb\" {puts hit} default {puts miss}}",
        "switch {a\\\nb} {{a b} {puts hit} default {puts miss}}",
        r#"switch "a\tb" a\tb {puts hit} default {puts miss}"#,
        r#"switch a\tb "a\tb" {puts hit} default {puts miss}"#,
        r"switch a\$b {a\$b {puts hit} default {puts miss}}",
        r"switch a\[b {a\[b {puts hit} default {puts miss}}",
        "set s \"a\\nb\"\nswitch $s {a\\nb {puts hit} default {puts miss}}",
        r#"switch -glob -- a\nb {"a\nb" {puts hit} default {puts miss}}"#,
        r"switch -glob -- a\$b {a\$b {puts hit} default {puts miss}}",
    ];
    for source in programs {
        for dialect in ["tcl8.4", "tcl8.6", "tcl9.0"] {
            assert_eq!(
                the_fold(source, dialect).replacement,
                "puts hit\n",
                "{dialect}: {source}"
            );
        }
    }
}

/// Before 8.5 `switch` reads every leading word that starts with `-` as an
/// option, however many words follow, so a subject holding `-glob` is one:
/// tclsh 8.4 rejects the program with `bad option`, where 8.5 to 9.1 select
/// the `-glob` arm and print `G`. A release that may be 8.4 leaves the
/// statement alone; `--` ends the run and a subject that does not start with
/// `-` is read by no scan, so those fold under every release.
#[test]
fn a_subject_a_release_may_read_as_an_option_is_left_alone_before_8_5() {
    crate::install_surfaces();
    let bare = "set x -glob\nswitch $x {-glob {puts G} default {puts D}}\n";
    let escaped = "switch \\x2dglob {-glob {puts G} default {puts D}}\n";
    for source in [bare, escaped] {
        for dialect in ["tcl8.4", "f5-irules", "tk"] {
            assert!(
                run_pass_in(source, dialect)
                    .iter()
                    .all(|o| o.code != DiagCode::O112),
                "{dialect}: {source}"
            );
        }
        for dialect in ["tcl8.5", "tcl8.6", "tcl9.0"] {
            assert_eq!(
                the_fold(source, dialect).replacement,
                "puts G",
                "{dialect}: {source}"
            );
        }
    }
    let ended = "set x -glob\nswitch -- $x {-glob {puts G} default {puts D}}\n";
    let plain = "set x a\nswitch $x {a {puts A} default {puts D}}\n";
    for dialect in ["tcl8.4", "tcl8.6", "tk"] {
        assert_eq!(the_fold(ended, dialect).replacement, "puts G", "{dialect}");
        assert_eq!(the_fold(plain, dialect).replacement, "puts A", "{dialect}");
    }
}

/// With pattern and body words the subject is inside the option scan on
/// every release — 8.5 to 9.1 stop the scan with two words left, and a
/// pattern and its body are two words — so a variable holding `-glob` is an
/// option there too: every tclsh rejects the program below with `extra
/// switch pattern with no body`. The statement is left alone under every
/// profile; a value that does not start with `-` folds through the
/// statement's selection record, and `--` ends the run.
#[test]
fn a_subject_inside_the_scan_of_the_arms_as_words_is_left_alone_on_every_release() {
    crate::install_surfaces();
    let bare = "set x -glob\nswitch $x a {puts A} default {puts D}\n";
    let plain = "set x a\nswitch $x a {puts A} default {puts D}\n";
    let ended = "set x -glob\nswitch -- $x -glob {puts G} default {puts D}\n";
    for dialect in ["tcl8.4", "f5-irules", "tk", "tcl8.5", "tcl8.6", "tcl9.0"] {
        assert!(
            run_pass_in(bare, dialect)
                .iter()
                .all(|o| o.code != DiagCode::O112),
            "{dialect}"
        );
        assert_eq!(the_fold(plain, dialect).replacement, "puts A", "{dialect}");
        assert_eq!(the_fold(ended, dialect).replacement, "puts G", "{dialect}");
    }
}

#[test]
fn nested_elimination_runs_on_inner_bodies() {
    crate::install_surfaces();
    let opts = run_pass("if {1} { if {0} { puts never } else { puts here } }");
    // Outer if is constant-true → one O112. Inner if is
    // constant-false with else → another O112.
    let count = opts.iter().filter(|o| o.code == DiagCode::O112).count();
    assert!(
        count >= 2,
        "expected both outer + inner eliminations, got {opts:?}",
    );
}

#[test]
fn unknown_condition_produces_no_fold() {
    crate::install_surfaces();
    // `$x` has no lattice binding → eval returns None → no
    // O112 from the if. Branch-folding isn't run here.
    let opts = run_pass("if {$x} { ok } else { bad }");
    assert!(opts.iter().all(|o| o.code != DiagCode::O112));
}

/// No O112 folds a condition over a name the lattice cannot pin: one an
/// arm of a `switch` the flow graph keeps as one statement writes, one a
/// callback script writes, and one a command the module cannot see may
/// write, as it may write `::g` — a top-level name, or a procedure's local
/// through `upvar 1`. A name none of them writes and a name a procedure
/// the module defines leaves alone still fold.
#[test]
fn o112_leaves_a_condition_over_a_name_the_lattice_cannot_pin() {
    crate::install_surfaces();
    for source in [
        "set go 1\nswitch -glob -- [gets stdin] { q* { set go 0 } }\nif {$go} { puts a } else { puts b }",
        "set go 1\nswitch -nocase -- [gets stdin] { q { set go 0 } }\nif {$go} { puts a } else { puts b }",
        "set go 1\nswitch -regexp -- [gets stdin] { {^q} { set go 0 } }\nif {$go} { puts a } else { puts b }",
        "set go 1\nswitch -glob -- [gets stdin] { x - q* { set go 0 } }\nif {$go} { puts a } else { puts b }",
        "proc p {} {\n set go 1\n switch -glob -- [gets stdin] { q* { set go 0 } }\n if {$go} { puts a } else { puts b }\n}",
        "set go 1\ntrace add variable x write { set ::go 0 ;# }\nset x 1\nif {$go} { puts a } else { puts b }",
        "set go 1\nafter idle {set ::go 0}\nif {$go} { puts a } else { puts b }",
        "set g 5\nfoo\nif {$g} { puts a } else { puts b }",
        "set ::g 5\nfoo\nif {$::g} { puts a } else { puts b }",
        "proc p {} {\n set g 5\n foo\n if {$g} { puts a } else { puts b }\n}",
    ] {
        assert!(
            run_pass(source).iter().all(|o| o.code != DiagCode::O112),
            "{source}"
        );
    }
    for source in [
        "set go 1\nswitch -glob -- [gets stdin] { q* { set other 0 } }\nif {$go} { puts a } else { puts b }",
        "proc foo {} { puts hi }\nset g 5\nfoo\nif {$g} { puts a } else { puts b }",
    ] {
        assert!(
            run_pass(source).iter().any(|o| o.code == DiagCode::O112),
            "{source}"
        );
    }
}

#[test]
// Implementation contract: naming.variable.optimiser-source-environment
// docs/design/analysis/name-resolution-proofs/optimiser-source-environment.md
fn original_sccp_environment_withdraws_rebound_source_names_despite_display_collisions() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let source = "proc p {} {set firstcell OLD; set secondcell NEW; upvar 0 firstcell a; set observed $a; upvar 0 secondcell a; return $a}; p";
    let mut unit = CompilationUnit::build_for_dialect(source, registry.facts(), false, "tcl8.6");
    let function = {
        let id = fixture_id(&unit.procedures, "::p");
        unit.procedures.get_mut(&id)
    }
    .unwrap();
    let mut reads = Vec::new();
    for (&block, body) in &function.ssa.blocks {
        for index in (0..body.statements.len()).chain(std::iter::once(usize::MAX)) {
            let view = SsaSourceView::at_statement(&function.ssa, block, index);
            let Some(tokens) = view.source_tokens() else {
                continue;
            };
            for access in tokens
                .facts
                .variable_accesses
                .iter()
                .filter(|access| access.original_spelling == "$a")
            {
                let read = view
                    .read_reference(&access.source, &access.original_spelling)
                    .expect("the original alias read has its own value receipt");
                reads.push(read);
            }
        }
    }
    assert_eq!(
        reads.len(),
        2,
        "the separate original alias read points are retained"
    );
    assert_ne!(reads[0].symbol, reads[1].symbol);
    assert_ne!(
        function
            .ssa
            .cell_key(reads[0].symbol)
            .expect("the first original read retains its location"),
        function
            .ssa
            .cell_key(reads[1].symbol)
            .expect("the second original read retains its location")
    );
    assert!(reads.iter().all(|read| read.version.is_some()));
    assert!(
        SsaSourceView::unpositioned(&function.ssa)
            .symbol("a")
            .is_none()
    );
    assert!(
        reads
            .iter()
            .any(|read| function.ssa.var_name(read.symbol) == "a")
    );

    // Isolate projection from SCCP evaluation: the two actual cell versions
    // receive different constant lattice entries, not a new name binding.
    function.sccp.values.clear();
    for (read, value) in reads.iter().zip([7, 9]) {
        function.sccp.values.insert(
            (read.symbol, read.version.unwrap()),
            LatticeValue::Const(ConstValue::int(value)),
        );
    }
}

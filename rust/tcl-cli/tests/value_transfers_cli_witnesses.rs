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

//! The value-transfer design's end-to-end witnesses: the interface page's
//! programs through every verb of the shipped binary, under each release.
//! Shared helpers live in `common/mod.rs`.

mod common;

#[path = "common/reports.rs"]
mod reports;

#[path = "common/program_four.rs"]
mod program_four;
#[path = "common/rewrite.rs"]
mod rewrite;

use common::{RELEASES, run_tcl, run_tclsh_file, tcl, tclshs_from};
use program_four::{PROGRAM_FOUR_ARMS, PROGRAM_FOUR_BUILD, scratch_workspace};
use reports::{diagnostics_at, run_tclsh};
use rewrite::{opt_under, rewrite_behaves_alike, statements_of};
use std::path::Path;
use std::process::Command;

/// #3222: spelling a substituted operand as a literal can select a
/// different Tcl bytecode instruction.
#[test]
fn forwarding_an_increment_operand_preserves_native_dispatch() {
    let program = r#"
proc positive {} {
    set n 9223372036854775807
    set d 1
    puts "positive=[incr n $d]"
}
proc negative {} {
    set n -9223372036854775808
    set d -1
    puts "negative=[incr n $d]"
}
proc literal_positive {} {
    set n 9223372036854775807
    puts "literal positive=[incr n 1]"
}
proc literal_negative {} {
    set n -9223372036854775808
    puts "literal negative=[incr n -1]"
}
proc compound {} {
    set n 9223372036854775807
    set d 1
    puts "compound=[list [::incr n "0${d}"]]"
}
proc outside_immediate_range {} {
    set n -9223372036854775808
    set d -128
    puts "outside=[incr n $d]"
}
proc ordinary {} {
    set n 40
    set d 1
    puts "ordinary=[incr n $d]"
    puts "plain=$d"
    puts "nested=[set ordinary_target $d]"
}
positive
negative
literal_positive
literal_negative
compound
outside_immediate_range
ordinary
"#;
    for (series, tclsh) in tclshs_from("8.4") {
        let shell = Path::new(&tclsh);
        let original = run_tclsh_file(shell, program).expect("reference run");
        for dialect in [series, ""] {
            let rewritten = statements_of(&opt_under(program, dialect));
            assert_eq!(
                run_tclsh_file(shell, &rewritten).as_ref(),
                Some(&original),
                "profile tcl{dialect}, Tcl {series}:\n{rewritten}"
            );
            assert!(rewritten.contains(r#"puts "plain=1""#), "{rewritten}");
            assert!(rewritten.contains("[incr n -128]"), "{rewritten}");
            assert!(rewritten.contains("[set ordinary_target 1]"), "{rewritten}");
        }
    }
}

/// Native Tcl retains the compiler callback when `incr` is renamed.
#[test]
fn interpolating_an_increment_under_a_namespace_local_rename_preserves_dispatch() {
    let program = r#"
namespace eval ns::nested {}
rename incr ns::nested::plus
proc ::ns::nested::bare_head {} {
    set n 9223372036854775807
    set d 1
    puts "bare=[plus n $d]"
    puts $n
}
proc ::ns::relative_head {} {
    set n 9223372036854775807
    set d 1
    puts "relative=[nested::plus n $d]"
    puts $n
}
ns::nested::bare_head
ns::relative_head
"#;
    for (series, tclsh) in tclshs_from("9.0") {
        for dialect in ["tcl".to_owned(), format!("tcl{series}")] {
            // Isolate the interpolation rewrite from generic-call liveness.
            let rewritten = run_tcl(&[
                "opt",
                "--source",
                program,
                "--profile",
                "off",
                "--enable",
                "O100",
                "--dialect",
                &dialect,
            ]);
            let shell = Path::new(&tclsh);
            let original = run_tclsh_file(shell, program).expect("reference run");
            assert_eq!(
                run_tclsh_file(shell, &statements_of(&rewritten)).as_ref(),
                Some(&original),
                "profile {dialect}, Tcl {series}:\n{rewritten}"
            );
        }
    }
}

/// #2933: a command can store a different value from the inline opcode.
#[test]
fn an_increment_whose_result_depends_on_dispatch_is_not_forwarded() {
    let program = r"
set n 2147483647
expr {$n+1}
incr n
puts $n
set n -2147483648
expr {$n-1}
incr n -1
puts $n
proc implicit_step {} {
    set n 9223372036854775807
    incr n
    return $n
}
proc explicit_step {} {
    set n 9223372036854775807
    incr n 1
    return $n
}
proc negative_step {} {
    set n -9223372036854775808
    incr n -1
    return $n
}
proc in_range {} {
    set n 40
    incr n
    return $n
}
puts [implicit_step]
puts [explicit_step]
puts [negative_step]
puts [in_range]
set n 9223372036854775807
expr {$n+1}
incr n
puts $n
";
    for (series, tclsh) in tclshs_from("8.4") {
        let tclsh = Path::new(&tclsh);
        let original = run_tclsh_file(tclsh, program).expect("reference run");
        for dialect in [series, ""] {
            let optimised = statements_of(&opt_under(program, dialect));
            let actual = run_tclsh_file(tclsh, &optimised);
            assert_eq!(
                actual.as_ref(),
                Some(&original),
                "profile tcl{dialect}, Tcl {series}:\n{optimised}"
            );
            assert!(
                optimised.lines().any(|line| line == "puts 41"),
                "{optimised}"
            );
        }
    }
}

/// #2305, #2370: at the top level of the root namespace `go`, `::go` and
/// `::::go` name one variable, so a write through one spelling is seen by a
/// read through another, by the constant and by a test's narrowing alike.
/// `argv` is empty when tclsh runs the file, so each conditional write runs.
#[test]
fn root_frame_spellings_of_one_variable_see_each_others_writes() {
    let programs = [
        "set go 1\nif {[llength $argv] == 0} { set ::go 0 }\nif {$go} {puts a} else {puts b}\n",
        "set go 1\nif {[llength $argv] == 0} { set ::::go 0 }\nif {$go} {puts a} else {puts b}\n",
        "set go 1\nif {[llength $argv] == 0} { set go 0 }\nif {$::go} {puts a} else {puts b}\n",
        "set z a\nset ::z c\nset w $z\nputs $w\n",
        "set ::z a\nset z c\nset w $::z\nputs $w\n",
        "set a(k) a\nset ::a(k) c\nputs $a(k)\n",
        "proc foo {} {}\nset ::g 5\nfoo\nif {$g} {puts yes}\n",
        "proc foo {} {}\nset g 5\nfoo\nputs $::g\n",
        "set z [lindex $argv 0]\nif {$z eq \"\"} {\n    set ::z c\n    if {$z eq \"c\"} {puts changed} else {puts same}\n}\n",
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for program in programs {
            rewrite_behaves_alike(program, series, &tclsh);
        }
    }
    for program in programs {
        let found = diagnostics_at(program, "tcl8.6", &[]);
        assert!(
            !found
                .iter()
                .any(|(_, _, code)| ["I230", "W210", "W211"].contains(&code.as_str())),
            "{program}\n{found:?}"
        );
    }

    // Another namespace's variable and a procedure's local stay distinct.
    let distinct = "set go 1\nif {[llength $argv] == 0} { set ::tcl::go 0 }\nif {$go} {puts a} else {puts b}\n";
    let found = diagnostics_at(distinct, "tcl8.6", &[]);
    assert!(
        found
            .iter()
            .any(|(line, _, code)| *line == 3 && code == "I230"),
        "{found:?}"
    );
    let local = "proc p {} {\n    set z a\n    set ::z c\n    set w $z\n    puts $w\n}\np\n";
    assert!(
        statements_of(&opt_under(local, "8.6")).contains("puts a"),
        "{local}"
    );
}

/// The value-transfer design's executable example, whose one home is
/// the compiler's test fixtures.
const TENANT_PACK: &str =
    include_str!("../../tcl-compiler/tests/fixtures/value_transfers/tenant.tclspec");

/// The example's three spellings: its own name, the rename, and the
/// subcommand form whose operand sits one word later.
const TENANT_SPELLINGS: [&str; 3] = ["tenant::label", "tenant::tag", "tenant label"];

/// [`run_tcl`] with `workspace` as the working directory, so the pack in
/// its `.tcl-lsp/` is the one discovered.
fn run_tcl_in(workspace: &Path, args: &[&str]) -> String {
    let output = tcl()
        .current_dir(workspace)
        .args(args)
        .output()
        .expect("failed to spawn tcl binary");
    assert!(
        output.status.success(),
        "tcl {args:?} exited {:?}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("utf-8 stdout")
}

/// The three spellings, one statement each: `set a [tenant::label acme]`,
/// `set b [tenant::tag acme]`, `set c [tenant label acme]`.
fn one_statement_per_spelling(statement: impl Fn(char, &str) -> String) -> String {
    ['a', 'b', 'c']
        .into_iter()
        .zip(TENANT_SPELLINGS)
        .map(|(variable, spelling)| statement(variable, spelling))
        .collect::<Vec<_>>()
        .join("\n")
}

/// `tcl explore --show sccp --text` over one assignment per spelling in
/// `workspace`: each variable holds `tenant:acme`, from the implementation
/// route, and every answer is evaluated.
fn assert_the_explorer_folds(workspace: &Path) {
    let source = one_statement_per_spelling(|variable, spelling| {
        format!("set {variable} [{spelling} acme]")
    });
    let explored = run_tcl_in(
        workspace,
        &[
            "explore",
            "--source",
            &source,
            "--show",
            "sccp",
            "--text",
            "--no-colour",
        ],
    );
    for (variable, spelling) in ['a', 'b', 'c'].into_iter().zip(TENANT_SPELLINGS) {
        let head = spelling.split(' ').next().expect("a head");
        assert!(
            explored.contains(&format!("{variable}#1 = const('tenant:acme')")),
            "{spelling}:\n{explored}"
        );
        assert!(
            explored.contains(&format!("route {head}: implementation tenant.label.v1")),
            "{spelling}:\n{explored}"
        );
    }
    assert_eq!(
        explored.matches("· answer: evaluated").count(),
        3,
        "{explored}"
    );
    assert!(explored.contains("implementation 3"), "{explored}");
}

/// The completion test on the CLI and the pack surfaces
/// (`docs/design/compiler/value-transfers.md` § *The completion test*),
/// beside `the_completion_test_needs_no_consumer_edit` in the compiler
/// witnesses: the executable example's three spellings, from a workspace
/// pack alone, fold `acme` to `tenant:acme` in `tcl explore`, make the
/// condition over it constant in `tcl diag` (I230) and forward the constant
/// in `tcl opt` (O100). `tcl spec export`'s canonical pack and a studio
/// form edit of each declaration keep all three evaluators — the renderer
/// writes a `-native` placeholder for the body it cannot draw, and the
/// studio carries the author's own bytes forward over it — and each folds
/// again from its own workspace. A workspace without the pack folds
/// nothing.
#[test]
fn the_completion_test_reaches_every_surface() {
    let workspace = scratch_workspace("fixture", Some(TENANT_PACK));
    assert_the_explorer_folds(&workspace);
    let conditions = one_statement_per_spelling(|_, spelling| {
        format!("if {{[{spelling} acme] eq \"tenant:acme\"}} {{puts yes}} else {{puts no}}")
    });
    let diagnosed = run_tcl_in(&workspace, &["diag", "--source", &conditions]);
    assert_eq!(
        diagnosed.matches("I230").count(),
        3,
        "every condition is constant:\n{diagnosed}"
    );
    let forwarded = one_statement_per_spelling(|variable, spelling| {
        format!("set {variable} [{spelling} acme]; puts ${variable}")
    });
    let opt_with = |extra: &[&str]| {
        let head = ["opt", "--source", forwarded.as_str(), "--profile", "full"];
        run_tcl_in(&workspace, &[head.as_slice(), extra].concat())
    };
    let optimised = opt_with(&["--dialect", "tcl8.6"]);
    assert_eq!(
        optimised.matches("puts tenant:acme").count(),
        3,
        "{optimised}"
    );
    assert!(optimised.contains("O100"), "{optimised}");
    // The body's `string cat` raises before 8.6, so with no release named
    // the rewrite has no answer every release shares (#2373).
    let unnamed = opt_with(&[]);
    assert_eq!(unnamed.trim_end(), forwarded, "{unnamed}");

    let bare = scratch_workspace("bare", None);
    let explored = run_tcl_in(
        &bare,
        &[
            "explore",
            "--source",
            "set r [tenant::label acme]",
            "--show",
            "sccp",
            "--text",
            "--no-colour",
        ],
    );
    assert!(explored.contains("r#1 = overdefined"), "{explored}");
    assert!(
        explored.contains("implementation 0") && !explored.contains("tenant:acme"),
        "{explored}"
    );

    let exported = run_tcl_in(&workspace, &["spec", "export", ".tcl-lsp/tenant.tclspec"]);
    assert_eq!(
        exported
            .matches("evaluate -implementation tenant.label.v1")
            .count(),
        3,
        "{exported}"
    );
    let from_export = scratch_workspace("exported", Some(&exported));
    assert_the_explorer_folds(&from_export);

    let mut store = tcl_spec_studio::store::PackStore::from_source(TENANT_PACK);
    // A declared implementation's body is not on the spec, so the draft names
    // `semantics` as the part it cannot recover and the renderer writes the
    // `-native` placeholder in its place: the loss is stated, never silent,
    // and the studio's carry-forward below is what keeps the body.
    let drafted = store.draft("tenant::label").expect("tenant::label").clone();
    assert!(
        drafted[tcl_spec_studio::draft::UNRENDERABLE_KEY]
            .as_array()
            .is_some_and(|lost| lost.iter().any(|key| key == "semantics")),
        "{drafted:?}"
    );
    let rendered = tcl_spec_studio::render_spectcl::render_pack(&[drafted], "tenant");
    assert!(
        rendered.contains("semantics -native tenant::label::semantics"),
        "{rendered}"
    );
    for name in ["tenant::label", "tenant::tag", "tenant"] {
        let mut edited = store.draft(name).expect(name).clone();
        edited.insert("return_type".to_owned(), serde_json::json!("String"));
        let write = store.set_command(name, &edited, false);
        assert!(
            write.dropped.is_empty(),
            "{name}: {:?}\n{}",
            write.dropped,
            store.source()
        );
    }
    let studio = store.source().to_owned();
    assert_eq!(
        studio
            .matches("evaluate -implementation tenant.label.v1")
            .count(),
        3,
        "{studio}"
    );
    assert!(!studio.contains("-native"), "{studio}");
    let from_studio = scratch_workspace("studio", Some(&studio));
    assert_the_explorer_folds(&from_studio);

    for root in [workspace, bare, from_export, from_studio] {
        let _ = std::fs::remove_dir_all(root);
    }
}

/// The shared-body arms: `baz` passes its body on with a bare `-`, the one
/// spelling every release reads alike, to `qux`'s, which never runs either.
const PROGRAM_FOUR_SHARED: &str =
    "{\n    baz     -\n    qux     { puts never }\n    default { puts always }\n}\n";

/// Program (4) yields I231 on the dead arm for every form of `switch`,
/// through the shipped binary: `tcl diag` reports the arm — `baz`'s pattern
/// at line 3, and `qux`'s at line 4 in the shared-body form — and `tcl opt
/// --profile full` folds the `switch` to `puts always`, which prints
/// `always` under every tclsh release that has the form, as the original
/// does. `-nocase` is 8.5's: a profile that may be 8.4 reports no arm and
/// keeps the statement, and tclsh 8.4 rejects the option.
#[test]
fn program_four_reaches_diag_and_opt_in_every_form() {
    let forms = [
        (
            "exact",
            format!("switch -- $acc {PROGRAM_FOUR_ARMS}"),
            "8.4",
        ),
        (
            "-glob",
            format!("switch -glob -- $acc {PROGRAM_FOUR_ARMS}"),
            "8.4",
        ),
        (
            "-regexp",
            format!("switch -regexp -- $acc {PROGRAM_FOUR_ARMS}"),
            "8.4",
        ),
        (
            "-nocase",
            format!("switch -nocase -- $acc {PROGRAM_FOUR_ARMS}"),
            "8.5",
        ),
        (
            "shared body",
            format!("switch -- $acc {PROGRAM_FOUR_SHARED}"),
            "8.4",
        ),
    ];
    for (form, switch, first) in forms {
        let source = format!("{PROGRAM_FOUR_BUILD}{switch}");
        let dead: &[u64] = if form == "shared body" { &[3, 4] } else { &[3] };
        let found = diagnostics_at(&source, "tcl8.6", &[]);
        for &line in dead {
            assert!(
                found.contains(&(line, 5, "I231".to_owned())),
                "{form}: I231 on line {line}: {found:?}\n{source}"
            );
        }
        let optimised = run_tcl(&[
            "opt",
            "--source",
            &source,
            "--profile",
            "full",
            "--dialect",
            "tcl8.6",
        ]);
        let statements: String = optimised
            .lines()
            .filter(|line| !line.starts_with('#'))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            statements.contains("puts always")
                && !statements.contains("puts never")
                && !statements.contains("switch")
                && optimised.contains("O112"),
            "{form}:\n{optimised}"
        );
        for (series, tclsh) in tclshs_from(first) {
            for program in [source.as_str(), optimised.as_str()] {
                assert_eq!(
                    run_tclsh(&tclsh, program),
                    Some((true, "always\n".to_owned())),
                    "{form} under tclsh{series}:\n{program}"
                );
            }
        }
    }

    let nocase = format!("{PROGRAM_FOUR_BUILD}switch -nocase -- $acc {PROGRAM_FOUR_ARMS}");
    for dialect in ["tcl8.4", "tk"] {
        assert!(
            !diagnostics_at(&nocase, dialect, &[])
                .iter()
                .any(|(_, _, code)| code == "I231"),
            "{dialect}: no selection is made"
        );
        let kept = run_tcl(&[
            "opt",
            "--source",
            &nocase,
            "--profile",
            "full",
            "--dialect",
            dialect,
        ]);
        assert!(kept.contains("switch -nocase"), "{dialect}:\n{kept}");
    }
    if let Some((_, tclsh)) = tclshs_from("8.4")
        .into_iter()
        .find(|(series, _)| *series == "8.4")
    {
        assert_eq!(
            run_tclsh(&tclsh, &nocase).map(|(ran, _)| ran),
            Some(false),
            "tclsh8.4 rejects -nocase"
        );
    }
}

/// The nested equality program: inside `if {$x eq "a"}`'s arm `x` is `a`, so
/// `if {$x eq "b"}` there never holds. The procedure's argument is a global
/// no call site pins, so the outer test is the only evidence.
const NESTED_EQUALITY: &str = "proc p {x} {\n    if {$x eq \"a\"} {\n        if {$x eq \"b\"} {puts never} else {puts inner}\n    }\n}\nset ::v a\np $::v\nset ::v b\np $::v\n";

/// The nested equality decides through the shipped binary under every
/// release: `tcl diag` reports I230 on the inner condition (line 3), `tcl
/// opt --profile full` drops `puts never`, and both programs print `inner`
/// under every tclsh release on the oracle's path.
#[test]
fn the_nested_equality_decides_through_diag_and_opt() {
    for series in RELEASES {
        let dialect = format!("tcl{series}");
        let found = diagnostics_at(NESTED_EQUALITY, &dialect, &[]);
        assert!(
            found
                .iter()
                .any(|(line, _, code)| *line == 3 && code == "I230"),
            "{dialect}: {found:?}"
        );
        let optimised = statements_of(&opt_under(NESTED_EQUALITY, series));
        assert!(!optimised.contains("puts never"), "{dialect}:\n{optimised}");
    }
    for (series, tclsh) in tclshs_from("8.4") {
        let optimised = statements_of(&opt_under(NESTED_EQUALITY, series));
        for program in [NESTED_EQUALITY, optimised.as_str()] {
            assert_eq!(
                run_tclsh(&tclsh, program),
                Some((true, "inner\n".to_owned())),
                "tclsh{series}:\n{program}"
            );
        }
    }
}

/// The eleven loop programs of the interface page (§ *Bounded-loop
/// enumeration*) through the shipped binary: each loop runs to its exit over
/// exact state, so `tcl diag` reports I230 on the branch after it (line 2) and
/// `tcl opt --profile full` keeps only the arm that runs, under every release
/// the analysis names; the original and the optimised program print the same
/// under every tclsh release on the oracle's path.
fn loop_witness(program: &str, condition: &str, holds: bool) {
    let tclshs = tclshs_from("8.4");
    let source = format!("{program}\nif {{{condition}}} {{puts yes}} else {{puts no}}\n");
    let (printed, dropped) = if holds { ("yes", "no") } else { ("no", "yes") };
    for series in RELEASES {
        let dialect = format!("tcl{series}");
        let found = diagnostics_at(&source, &dialect, &[]);
        assert!(
            found
                .iter()
                .any(|(line, _, code)| *line == 2 && code == "I230"),
            "{dialect}: {source}{found:?}"
        );
        let optimised = statements_of(&opt_under(&source, series));
        assert!(
            !optimised.contains(&format!("puts {dropped}")),
            "{dialect}: {source}{optimised}"
        );
        for (_, tclsh) in tclshs.iter().filter(|(found, _)| *found == series) {
            for text in [source.as_str(), optimised.as_str()] {
                assert_eq!(
                    run_tclsh(tclsh, text),
                    Some((true, format!("{printed}\n"))),
                    "tclsh{series}:\n{text}"
                );
            }
        }
    }
}

/// One test per loop witness, so the eleven run in parallel.
mod the_eleven_loop_witnesses {
    macro_rules! witness {
        ($name:ident, $program:expr, $condition:expr, $holds:expr) => {
            #[test]
            fn $name() {
                super::loop_witness($program, $condition, $holds);
            }
        };
    }

    witness!(
        for_runs_to_its_false_condition,
        "for {set i 0} {$i < 5} {incr i} {}",
        "$i == 5",
        true
    );
    witness!(
        for_sums_its_counter,
        "set t 0; for {set i 0} {$i < 4} {incr i} {incr t $i}",
        "$t == 6",
        true
    );
    witness!(
        for_stops_at_break,
        "for {set i 0} {$i < 10} {incr i} {if {$i == 3} break}",
        "$i == 3",
        true
    );
    witness!(
        for_skips_with_continue,
        "set t 0; for {set i 0} {$i < 4} {incr i} {if {$i == 1} continue; incr t}",
        "$t == 3",
        true
    );
    witness!(
        for_meets_a_fractional_bound,
        "for {set i 0} {$i < 2.5} {incr i} {}",
        "$i == 3",
        true
    );
    witness!(
        for_from_an_empty_start,
        "set i 0; for {} {$i < 3} {} {incr i 2}",
        "$i == 4",
        true
    );
    witness!(
        for_whose_body_writes_its_counter,
        "set n 0; for {set i 0} {$i < 3} {incr i} {set i [expr {$i + 1}]; incr n}",
        "$i == 4 && $n == 2",
        true
    );
    witness!(
        for_left_on_the_error_path,
        "catch {for {set i 0} {$i < 5} {incr i} {if {$i == 2} {error x}}}",
        "$i == 2",
        true
    );
    witness!(
        foreach_over_no_elements,
        "foreach x {} {}",
        "[info exists x]",
        false
    );
    witness!(
        foreach_over_a_short_list,
        "foreach {a b} {1 2 3} {}",
        "$a == 3 && $b eq \"\"",
        true
    );
    witness!(
        foreach_to_a_break,
        "set n 0; foreach x {1 2 3} {if {$x == 2} break; incr n}",
        "$n == 1 && $x == 2",
        true
    );
}

/// Through the shipped binary, `tcl opt --profile
/// full` folds `[p]` to `foo` — `p`'s return computed, the constant read
/// from its seedless lattice — and `tcl explore --show interproc` prints the
/// summary that answers it, foldable with the return shape `const('foo')`.
/// The original and the optimised program print `foo` under each release's
/// tclsh.
#[test]
fn o103_summary_path_folds_a_computed_return() {
    let source = "proc p {} {set x [string range foobar 0 2]; return $x}\nputs [p]\n";
    let tclshs = tclshs_from("8.4");
    for series in RELEASES {
        let optimised = statements_of(&opt_under(source, series));
        assert!(optimised.contains("puts foo"), "tcl{series}: {optimised}");
        for (_, tclsh) in tclshs.iter().filter(|(found, _)| *found == series) {
            for text in [source, optimised.as_str()] {
                assert_eq!(
                    run_tclsh(tclsh, text),
                    Some((true, "foo\n".to_owned())),
                    "tclsh{series}:\n{text}"
                );
            }
        }
    }
    let summary = run_tcl(&[
        "explore",
        "--source",
        source,
        "--show",
        "interproc",
        "--text",
        "--no-colour",
    ]);
    assert!(summary.contains("foldable: yes"), "{summary}");
    assert!(summary.contains("return shape: const('foo')"), "{summary}");
}

/// A procedure whose callee reads a namespace variable by substitution is
/// not pure, so O103 leaves `[main]`: the read fires the trace the script
/// installed (#2332). tclsh 8.5 to 9.1 print `traced` then `ok` for both the
/// original and the optimised program (8.4 has no `apply`).
#[test]
fn o103_keeps_a_call_whose_callee_reads_a_namespace_variable() {
    let source = "set ::seen 0\nproc x {} {return $::seen}\n\
        trace add variable ::seen read {apply {{args} {puts traced}}}\n\
        proc main {} {set u [x]; return ok}\nputs [main]\n";
    let tclshs = tclshs_from("8.5");
    for series in RELEASES.into_iter().filter(|series| *series >= "8.5") {
        let optimised = statements_of(&opt_under(source, series));
        assert!(
            optimised.contains("puts [main]"),
            "tcl{series}: {optimised}"
        );
        for (_, tclsh) in tclshs.iter().filter(|(found, _)| *found == series) {
            for text in [source, optimised.as_str()] {
                assert_eq!(
                    run_tclsh(tclsh, text),
                    Some((true, "traced\nok\n".to_owned())),
                    "tclsh{series}:\n{text}"
                );
            }
        }
    }
}

/// The `bump` of the summary witnesses.
const BUMP: &str = "proc bump {name {by 1}} {upvar 1 $name v; incr v $by}\n";

/// The seven summary witnesses through the shipped binary (the compiler's
/// `the_seven_summary_witnesses`): under each release's dialect `tcl opt
/// --profile full` leaves the line each call proves or keeps, and the original
/// and the optimised program print alike under that release's tclsh, or stop
/// alike, with nothing printed, where 8.4's `incr` raises on an absent
/// variable.
fn summary_witness(source: &str, printed: &str, first: &str, line: &str, line_before: &str) {
    let tclshs = tclshs_from("8.4");
    for series in RELEASES {
        let optimised = statements_of(&opt_under(source, series));
        let expected = if series >= first { line } else { line_before };
        assert!(
            optimised.lines().any(|found| found == expected),
            "tcl{series}: {expected}\n{optimised}"
        );
        let output = if series >= first {
            Some((true, printed.to_owned()))
        } else {
            Some((false, String::new()))
        };
        for (_, tclsh) in tclshs.iter().filter(|(found, _)| *found == series) {
            for text in [source, optimised.as_str()] {
                assert_eq!(run_tclsh(tclsh, text), output, "tclsh{series}:\n{text}");
            }
        }
    }
}

/// One test per summary witness: the program, what it prints, the first
/// release that prints it, and the line `tcl opt` leaves from that release
/// and before it.
mod the_seven_summary_witnesses {
    use super::{BUMP, summary_witness};

    #[test]
    fn bump_twice() {
        let source = format!("{BUMP}set n 1\nbump n\nbump n 2\nputs $n\n");
        summary_witness(&source, "4\n", "8.4", "puts 4", "puts 4");
    }

    #[test]
    fn reset_unbinds() {
        let source = "proc reset {name} {upvar 1 $name v; unset v}\nset m 1\nreset m\n\
                      if {[info exists m]} {puts bound} else {puts unbound}\n";
        let kept = "if {0} {} else {puts unbound}";
        summary_witness(source, "unbound\n", "8.4", kept, kept);
    }

    #[test]
    fn twice_through_its_own_alias() {
        let source = format!(
            "{BUMP}proc twice {{name}} {{upvar 1 $name w; bump w; bump w}}\n\
             set t 1\ntwice t\nputs $t\n"
        );
        summary_witness(&source, "3\n", "8.4", "puts 3", "puts 3");
    }

    #[test]
    fn a_global_bound_without_a_value() {
        let source = "proc g {} {set ::counter 5}\ng\nputs $::counter\n";
        summary_witness(source, "5\n", "8.4", "puts $::counter", "puts $::counter");
    }

    #[test]
    fn recursion_on_the_argument_sensitive_path() {
        let source = "proc rec {n} {if {$n <= 0} {return 0}; expr {$n + [rec [expr {$n - 1}]]}}\n\
                      puts [rec 4]\n";
        summary_witness(source, "10\n", "8.4", "puts 10", "puts 10");
    }

    #[test]
    fn a_counter_incremented_from_absent() {
        let source = "proc ctr {} {incr ::hits}\nctr\nctr\nputs $::hits\n";
        summary_witness(source, "2\n", "8.5", "puts $::hits", "puts $::hits");
    }

    #[test]
    fn bump_of_an_absent_variable() {
        let source = format!("{BUMP}bump absent\nputs $absent\n");
        summary_witness(&source, "1\n", "8.5", "puts 1", "puts $absent");
    }
}

/// One summary serves both callers, and #2134's nested caller keeps the
/// callee whole, through the shipped binary: `tcl opt --profile full` leaves
/// `bump`'s `upvar 1 $name v` as written, and the original and the optimised
/// program print `2 11` and `2 11 11` under each release's tclsh.
#[test]
fn two_callers_share_one_summary() {
    let programs = [
        (
            "proc bump {name} {upvar 1 $name v; incr v}\nset n 1\nbump n\n\
             set other 10\nbump other\nputs \"$n $other\"\n",
            "2 11\n",
        ),
        (
            "proc bump {name} {\n  upvar 1 $name v\n  incr v\n}\nset n 1\nset m 10\n\
             bump n\nset z [bump m]\nputs \"$n $m $z\"\n",
            "2 11 11\n",
        ),
    ];
    let tclshs = tclshs_from("8.4");
    for (source, printed) in programs {
        for series in RELEASES {
            let optimised = statements_of(&opt_under(source, series));
            assert!(
                optimised.contains("upvar 1 $name v"),
                "tcl{series}: {optimised}"
            );
            for (_, tclsh) in tclshs.iter().filter(|(found, _)| *found == series) {
                for text in [source, optimised.as_str()] {
                    assert_eq!(
                        run_tclsh(tclsh, text),
                        Some((true, printed.to_owned())),
                        "tclsh{series}:\n{text}"
                    );
                }
            }
        }
    }
}

/// An `[info exists x]` guard proves the version it tested, not one an
/// `unset` in its body leaves: pinned Tcl 8.4–9.1 raise `can't read "x"` at
/// each W210 case and run every control (#2371).
#[test]
fn existence_guard_does_not_cover_a_later_unset() {
    let w210_lines = |source: &str, dialect: &str| -> Vec<u64> {
        diagnostics_at(source, dialect, &[])
            .into_iter()
            .filter_map(|(line, _, code)| (code == "W210").then_some(line))
            .collect()
    };
    for dialect in ["tcl8.6", "tcl9.0"] {
        for (source, expected) in [
            (
                "proc p {} {\n    set x 1\n    if {[info exists x]} {\n        unset x\n        puts $x\n    }\n}\np\n",
                &[5][..],
            ),
            (
                "proc p {} {\n    set x 1\n    if {[info exists x]} {\n        unset -nocomplain x\n        puts $x\n    }\n}\np\n",
                &[5],
            ),
            (
                "proc p {} {\n    set x 1\n    if {[info exists x]} {\n        unset x\n        return $x\n    }\n}\np\n",
                &[5],
            ),
            (
                "proc p {} {\n    set x 1\n    if {[info exists x]} {\n        puts $x\n    }\n}\np\n",
                &[],
            ),
            (
                "proc p {} {\n    set x 1\n    unset x\n    if {[info exists x]} {\n        puts $x\n    }\n}\np\n",
                &[],
            ),
            // A guard whose test finds the place unbound guards a region
            // that never runs, so nothing in it is read before set: a local
            // no write made, and an element no write made beside one that is.
            (
                "proc p {} {\n    if {[info exists x]} {\n        puts $x\n    }\n}\np\n",
                &[],
            ),
            (
                "proc p {} {\n    set a(k) 1\n    if {[info exists a(j)]} {\n        puts $a(j)\n    }\n}\np\n",
                &[],
            ),
            (
                "proc p {} {\n    set x 1\n    if {[info exists x]} {\n        unset x\n        set x 2\n        puts $x\n    }\n}\np\n",
                &[],
            ),
            (
                "proc p {} {\n    set x 1\n    if {[info exists x]} {\n        unset x\n    }\n    puts $x\n}\np\n",
                &[6],
            ),
            (
                "proc p {c} {\n    set x 1\n    if {$c && [info exists x]} {\n        unset x\n    }\n    puts $x\n}\np 1\n",
                &[6],
            ),
        ] {
            assert_eq!(w210_lines(source, dialect), expected, "{dialect}: {source}");
        }
    }
}

/// #2268: a read under a computed key (`[info exists a($k)]`, `[set
/// a($k)]`, `$a($k)`) or of the whole array (`array get a`, `parray a`) may
/// observe every element bound where it runs, so the `set a(x) 1` before it
/// is used — in a statement's words, a condition, a `return`, `foreach` or
/// `switch` word, or the body of a `while` whose condition substitutes a
/// command (the tcllib `cmdline.tcl` shape, kept whole as a barrier):
/// `tcl diag` reports no W211 and `tcl opt` keeps the store, so every
/// rewrite prints what tclsh prints. A literal key the program never stores,
/// `a(y)`, observes no other element: W211 still reports `a(x)`, and
/// `tcl opt` agrees and drops the store. Neither does a brace-quoted name,
/// `{a($k)}`, whose key is the two characters `$k`: W211 reports `a(x)` there
/// too, and every rewrite prints what tclsh prints.
#[test]
fn a_computed_key_or_whole_array_read_uses_every_element() {
    let reads = [
        "if {[info exists a($k)]} {puts yes} else {puts no}",
        "puts [info exists a($k)]",
        "if {[info exists a(${k})]} {puts yes}",
        "if {[info exists a([lindex x 0])]} {puts yes}",
        "return [info exists a($k)]",
        "return [set a($k)]",
        "foreach v [info exists a($k)] {puts $v}",
        "switch [info exists a($k)] {1 {puts yes} default {puts no}}",
        "while {[string length $k]} {if {[info exists a($k)]} {puts yes}; break}",
        "puts [set a($k)]",
        "puts $a($k)",
        "set v $a($k); puts $v",
        "puts [array get a]",
        "puts [array names a]",
        "puts [array size a]",
        "parray a",
    ];
    let tclshs = tclshs_from("8.4");
    for read in reads {
        let source = format!("proc p {{k}} {{ set a(x) 1; {read} }}\nputs [p x]\n");
        let found = diagnostics_at(&source, "tcl8.6", &[]);
        assert!(
            !found.iter().any(|(_, _, code)| code == "W211"),
            "the read uses `a(x)`: {found:?}\n{source}"
        );
        for (series, tclsh) in &tclshs {
            let optimised = rewrite_behaves_alike(&source, series, tclsh);
            assert!(
                optimised.contains("set a(x) 1"),
                "tcl{series}:\n{optimised}"
            );
        }
    }
    let control =
        "proc p {} { set a(x) 1; if {[info exists a(y)]} {puts yes} else {puts no} }\np\n";
    assert!(
        diagnostics_at(control, "tcl8.6", &[]).contains(&(1, 17, "W211".to_owned())),
        "{control}"
    );
    for (series, tclsh) in &tclshs {
        let optimised = rewrite_behaves_alike(control, series, tclsh);
        assert!(
            !optimised.contains("set a(x) 1"),
            "tcl{series}:\n{optimised}"
        );
    }
    for braced in [
        "proc p {} { set a(x) 1; if {[info exists {a($k)}]} {puts yes} else {puts no} }\np\n",
        "proc p {} { set a(x) 1; puts [info exists {a($k)}] }\np\n",
    ] {
        assert!(
            diagnostics_at(braced, "tcl8.6", &[]).contains(&(1, 17, "W211".to_owned())),
            "{braced}"
        );
        for (series, tclsh) in &tclshs {
            rewrite_behaves_alike(braced, series, tclsh);
        }
    }
}

/// #2268: an existence check under a computed key never raises, so the read
/// of the array it makes is no read-before-set, whether the array is set on
/// some paths or none: `tcl diag` reports no W210 for it in an `if`
/// condition inside or outside a loop, a statement word or a substitution
/// (the tcllib `docstrip_util.tcl` and `me_cpucore.tcl` shapes), and tclsh
/// runs each program cleanly. A value read under a computed key still reads
/// the array, and its W210 stays when the array is unset; so does a key that
/// itself reads the array's name (`a($a)`, `a([set a])`), which raises before
/// the check runs.
#[test]
fn a_computed_key_existence_check_is_no_read_before_set() {
    let checks = [
        "foreach j {1} {if {[info exists a($k)]} {break}}",
        "if {![info exists a($k)]} {set a($k) 0}",
        "if {[info exists a($k)] && [info exists b($k)]} {puts yes}",
        "puts [info exists a($k)]",
        "info exists a($k)",
        "set r [info exists a(${k},$k)]; puts $r",
    ];
    let tclshs = tclshs_from("8.4");
    for setter in ["", "if {$k eq \"m\"} {set a(m) 1}; "] {
        for check in checks {
            let source = format!("proc p {{k}} {{ {setter}{check} }}\np m\np n\n");
            let found = diagnostics_at(&source, "tcl8.6", &[]);
            assert!(
                !found.iter().any(|(_, _, code)| code == "W210"),
                "an existence check reads nothing unset: {found:?}\n{source}"
            );
            for (series, tclsh) in &tclshs {
                assert!(
                    run_tclsh(tclsh, &source).is_some_and(|(ok, _)| ok),
                    "tcl{series}:\n{source}"
                );
            }
        }
    }
    let read = "proc p {k} { puts $a($k) }\np m\n";
    assert!(
        diagnostics_at(read, "tcl8.6", &[])
            .iter()
            .any(|(_, _, code)| code == "W210"),
        "{read}"
    );
    for read in [
        "proc p {} { if {[info exists a($a)]} {puts yes} }\np\n",
        "proc p {} { puts [info exists a(${a})] }\np\n",
        "proc p {} { set r [info exists a([set a])]; puts $r }\np\n",
    ] {
        assert!(
            diagnostics_at(read, "tcl8.6", &[])
                .iter()
                .any(|(_, _, code)| code == "W210"),
            "the key reads `a`: {read}"
        );
        for (series, tclsh) in &tclshs {
            assert!(
                run_tclsh(tclsh, read).is_some_and(|(ok, _)| !ok),
                "tcl{series} raises:\n{read}"
            );
        }
    }
}

/// `script` run from a file under `tclsh` in the C locale, whose system
/// encoding (`iso8859-1`) Tcl 8.4–8.6 read a script in: its exit code and
/// the bytes it printed.
fn run_tclsh_in_c_locale(tclsh: &str, script: &str) -> (Option<i32>, Vec<u8>) {
    let path = std::env::temp_dir().join(format!(
        "value-transfers-cli-c-locale-{}-{:x}.tcl",
        std::process::id(),
        script.bytes().fold(0u64, |hash, byte| hash
            .wrapping_mul(31)
            .wrapping_add(u64::from(byte)))
    ));
    std::fs::write(&path, script).expect("write the script");
    let output = Command::new(tclsh)
        .arg(&path)
        .env("LC_ALL", "C")
        .env("LANG", "C")
        .output()
        .expect("run tclsh");
    let _ = std::fs::remove_file(&path);
    (output.status.code(), output.stdout)
}

/// #2129, #2248: Tcl 8.4–8.6 read a script in `encoding system`, so under
/// `iso8859-1` a non-ASCII value written into the source reads back as its
/// UTF-8 bytes, where the program computed one character (`format %c 233`
/// prints the byte E9, `puts é` the bytes C3 A9). A rewrite under a target
/// that reads source so (an 8.x release, or `tcl`, which names none) keeps
/// a computed non-ASCII value out of the source; 9.0 reads UTF-8 and folds.
#[test]
fn a_non_ascii_value_stays_out_of_source_a_release_decodes_by_locale() {
    let witnesses = [
        "set s [format %c 233]; puts $s",
        "proc p {} {set s [format %c 233]; return $s}; puts [p]",
        "puts [string repeat \\u00e9 2]",
        "puts [list \\u00e9 a]",
        "puts [lindex [list \\u00e9 a] 0]",
    ];
    for source in witnesses {
        let source = format!("{source}\n");
        let release_less = statements_of(&opt_under(&source, ""));
        assert!(release_less.is_ascii(), "tcl:\n{source}---\n{release_less}");
        for (series, tclsh) in tclshs_from("8.4") {
            let optimised = statements_of(&opt_under(&source, series));
            if series < "9.0" {
                assert!(
                    optimised.is_ascii(),
                    "tcl{series}:\n{source}---\n{optimised}"
                );
            }
            let original = run_tclsh_in_c_locale(&tclsh, &source);
            for rewrite in [&optimised, &release_less] {
                assert_eq!(
                    original,
                    run_tclsh_in_c_locale(&tclsh, rewrite),
                    "tclsh{series}:\n{source}---\n{rewrite}"
                );
            }
        }
    }
    let folded = statements_of(&opt_under("set s [format %c 233]; puts $s\n", "9.0"));
    assert!(folded.contains("puts \u{e9}"), "{folded}");
}

/// `tcl opt --profile full` over `source` under `dialect`, or under the
/// dialect `opt` settles on when none is named.
fn opt_in(source: &str, dialect: Option<&str>) -> String {
    let mut args = vec!["opt", "--source", source, "--profile", "full"];
    if let Some(dialect) = dialect {
        args.extend(["--dialect", dialect]);
    }
    run_tcl(&args)
}

/// `tcl minify --aggressive` over `source` under `dialect`, or under the
/// dialect it settles on when none is named.
fn minify_in(source: &str, dialect: Option<&str>) -> String {
    let mut args = vec!["minify", "--aggressive", "--source", source];
    if let Some(dialect) = dialect {
        args.extend(["--dialect", dialect]);
    }
    run_tcl(&args)
}

/// #2431, #2234, #2373: a profile that names no release (`tcl`, and the
/// one `opt` settles on for a source that names none) stands for every
/// release, so it folds only what each release answers alike. Some release
/// answers each kept witness apart (an 8.5 or 9.0 operator, numeral,
/// command or subcommand, `\x` reading two digits from 8.6, a double 8.4
/// prints in twelve digits), so the rewrite keeps it. It keeps an `if` test
/// they answer apart too, and every tclsh from 8.4 runs that rewrite, its
/// aggressive minification and each folded control's as it runs the source.
#[test]
fn a_release_less_rewrite_keeps_what_the_releases_answer_apart() {
    let kept = [
        "puts [expr {0o17 + 1_000}]",
        "puts [expr {2**3}]",
        "puts [expr {\"a\" in {a b}}]",
        "puts [expr {\"a\" lt \"b\"}]",
        "puts [string cat a b]",
        "puts [string reverse abc]",
        "puts [dict create a 1]",
        "puts [lrepeat 2 x]",
        "puts [lreverse {a b}]",
        "puts [string length \"\\x41424344\"]",
        "puts [expr {0.1 + 0.2}]",
        "set z \"\\x41424344\"; puts [string length $z]",
        "proc p {} {return [expr {10000000000000002.0}]}; puts [p]",
    ];
    // The test the releases answer apart stays; the value it reads may not.
    let tested = [(
        "proc q {x} { if {$x == \"1_000\"} { set y $x; puts \"<$y>\" } else { puts no } }\nq 1000",
        "== \"1_000\"} {",
    )];
    let folded = [
        ("puts [expr {1 + 2}]", "puts 3"),
        ("puts [string length abc]", "puts 3"),
    ];
    let tclshs = tclshs_from("8.4");
    let runs_alike = |source: &str, optimised: &str, dialect: Option<&str>| {
        for (series, tclsh) in &tclshs {
            assert_eq!(
                run_tclsh(tclsh, source),
                run_tclsh(tclsh, optimised),
                "tclsh{series} {dialect:?}:\n{source}"
            );
        }
    };
    for dialect in [Some("tcl"), None] {
        for source in kept {
            let optimised = statements_of(&opt_in(&format!("{source}\n"), dialect));
            assert_eq!(optimised, source, "{dialect:?}");
        }
        for (source, test) in tested {
            let source = format!("{source}\n");
            let optimised = statements_of(&opt_in(&source, dialect));
            assert!(optimised.contains(test), "{dialect:?}:\n{optimised}");
            runs_alike(&source, &optimised, dialect);
            runs_alike(&source, &minify_in(&source, dialect), dialect);
        }
        for (source, expected) in folded {
            let source = format!("{source}\n");
            let optimised = statements_of(&opt_in(&source, dialect));
            assert_eq!(optimised.trim_end(), expected, "{dialect:?}");
            runs_alike(&source, &optimised, dialect);
        }
    }
}

/// #2413: `sharedvar` links a local to the cell both sides of the
/// connection share, so neither write is unused or dead however the events
/// are ordered or read. `tcl diag` reports no W211 or W220 for `mode`, and
/// `tcl opt --profile full` keeps both `set mode` lines, in the issue's
/// order, the reversed order and with a third event reading the cell. The
/// handler's ordinary `set scratch 1`, which nothing here reads, still draws
/// W211, and stays under a comment because another iRule may read it.
#[test]
fn sharedvar_writes_survive_diag_and_opt() {
    const ACCEPTED: &str = "when CLIENT_ACCEPTED {\n    sharedvar mode\n    set mode 1\n    \
                            set scratch 1\n}\n";
    const CONNECTED: &str = "when SERVER_CONNECTED {\n    sharedvar mode\n    \
                             if {$mode == 1} { log local0. \"one\" }\n    set mode 2\n}\n";
    const REQUEST: &str =
        "when HTTP_REQUEST {\n    sharedvar mode\n    log local0. \"mode $mode\"\n}\n";
    for (label, source) in [
        ("issue order", format!("{ACCEPTED}{CONNECTED}")),
        ("reversed", format!("{CONNECTED}{ACCEPTED}")),
        ("third event", format!("{ACCEPTED}{CONNECTED}{REQUEST}")),
    ] {
        let scratch_line = 1 + u64::try_from(
            source[..source.find("set scratch").expect("scratch")]
                .matches('\n')
                .count(),
        )
        .expect("a line number");
        let found = diagnostics_at(&source, "f5-irules", &[]);
        let liveness: Vec<&(u64, u64, String)> = found
            .iter()
            .filter(|(_, _, code)| code == "W211" || code == "W220")
            .collect();
        assert_eq!(
            liveness,
            [&(scratch_line, 9, "W211".to_owned())],
            "{label}: only the unread local is unused\n{source}"
        );

        let optimised = run_tcl(&[
            "opt",
            "--source",
            &source,
            "--profile",
            "full",
            "--dialect",
            "f5-irules",
        ]);
        let statements = statements_of(&optimised);
        assert!(statements.contains("set mode 1"), "{label}: {optimised}");
        assert!(statements.contains("set mode 2"), "{label}: {optimised}");
        assert!(statements.contains("set scratch 1"), "{label}: {optimised}");
        assert!(
            optimised.contains("# O126: 'scratch' may be unused"),
            "{label}: {optimised}"
        );
        assert!(!optimised.contains("'mode'"), "{label}: {optimised}");
        assert!(!optimised.contains("O109"), "{label}: {optimised}");
    }
}

#[test]
fn frame_alias_rewrites_preserve_a_write_three_frames_out() {
    let program = r"proc deep {} {uplevel 3 {::set x 2}}
proc w2 {} {deep}
proc w1 {} {w2}
proc outer {} {set x 1; w1; return $x}
puts [outer]
";
    for (series, tclsh) in tclshs_from("8.4") {
        assert_eq!(run_tclsh(&tclsh, program), Some((true, "2\n".to_owned())));
        rewrite_behaves_alike(program, series, &tclsh);
    }
}

#[test]
fn frame_alias_rewrites_preserve_a_write_through_an_embedded_wrapper() {
    for (inner, middle, outer) in [
        ("set result [deep]", "w2", "w1"),
        ("deep", "set result [w2]", "w1"),
        ("deep", "w2", "set result [w1]"),
    ] {
        let program = format!(
            "proc deep {{}} {{uplevel 3 {{::set x 2}}}}\n\
             proc w2 {{}} {{{inner}}}\n\
             proc w1 {{}} {{{middle}}}\n\
             proc outer {{}} {{set x 1; {outer}; return $x}}\n\
             puts [outer]\n"
        );
        for (series, tclsh) in tclshs_from("8.4") {
            assert_eq!(run_tclsh(&tclsh, &program), Some((true, "2\n".to_owned())));
            rewrite_behaves_alike(&program, series, &tclsh);
        }
    }
}

#[test]
fn frame_alias_rewrites_preserve_a_store_through_an_embedded_upvar() {
    let program = r"proc p {} {set _ [upvar #0 g local]; set local 1}
set g 0
p
puts $g
";
    for (series, tclsh) in tclshs_from("8.4") {
        assert_eq!(run_tclsh(&tclsh, program), Some((true, "1\n".to_owned())));
        rewrite_behaves_alike(program, series, &tclsh);
    }
}

#[test]
fn frame_alias_rewrites_preserve_a_store_through_a_computed_pair() {
    let program = r"proc paired {} {
    set first 1
    set second 2
    set source second
    set alias right
    upvar 0 first left $source $alias
    set left 3
    set right 4
    return [list $first $second]
}
puts [paired]
";
    for (series, tclsh) in tclshs_from("8.4") {
        assert_eq!(run_tclsh(&tclsh, program), Some((true, "3 4\n".to_owned())));
        rewrite_behaves_alike(program, series, &tclsh);
    }
}

#[test]
fn frame_alias_rewrites_preserve_a_caller_write_from_an_embedded_upvar() {
    let program = r"proc p {} {set _ [upvar 1 x local]; set local 2}
proc c {} {set x 1; p; return $x}
puts [c]
";
    for (series, tclsh) in tclshs_from("8.4") {
        assert_eq!(run_tclsh(&tclsh, program), Some((true, "2\n".to_owned())));
        rewrite_behaves_alike(program, series, &tclsh);
    }
}

#[test]
fn frame_alias_rewrites_preserve_a_computed_pair_from_a_workspace_pack() {
    let pack = r"speclib probe 2.1 {
    command probe::alias {
        arity 2..
        traits {CREATES_SCOPE_ALIAS}
        state_transitions {
            argument_shape Positional
            resolver from-frame-effect
        }
        frame_effect -level-word ArityParity -layout AliasPairs
    }
}
";
    let workspace = scratch_workspace("frame-alias", Some(pack));
    let bootstrap = "namespace eval ::probe {}\ninterp alias {} ::probe::alias {} ::upvar\n";
    for (alias_call, expected) in [
        ("probe::alias 1 known a $name b", "2\n"),
        ("probe::alias 1 known a x b", "2\n"),
        ("upvar 1 known a $name b", "2\n"),
        ("probe::alias 1 known a spare b", "1\n"),
    ] {
        let program = format!(
            "proc p {{name}} {{{alias_call}; set b 2}}\n\
             proc c {{}} {{set x 1; set known 0; p x; return $x}}\n\
             puts [c]\n"
        );
        for (series, tclsh) in tclshs_from("8.4") {
            let optimised = run_tcl_in(
                &workspace,
                &[
                    "opt",
                    "--source",
                    &program,
                    "--profile",
                    "full",
                    "--dialect",
                    &format!("tcl{series}"),
                ],
            );
            let original = run_tclsh_file(Path::new(&tclsh), &format!("{bootstrap}{program}"))
                .expect("original Tcl outcome");
            assert!(original.success(), "{original:?}");
            assert_eq!(original.stdout, expected.as_bytes());
            assert_eq!(
                run_tclsh_file(Path::new(&tclsh), &format!("{bootstrap}{optimised}")),
                Some(original),
                "tclsh{series}: {alias_call}\n{optimised}"
            );
        }
    }
    std::fs::remove_dir_all(workspace).expect("remove the scratch workspace");
}

/// #2129: `--source-encoding` declares how the target reads the script. The
/// file holds the UTF-8 bytes of `É` (`C3 89`): one character to a UTF-8
/// reader, two to an iso8859-1 one. A declared encoding folds under every
/// release, and the rewrite is written back in it, so 8.x prints the same
/// bytes in the C locale (`encoding system` iso8859-1) before and after.
#[test]
fn a_declared_source_encoding_folds_and_writes_the_bytes_the_target_reads() {
    let script: &[u8] = b"puts [string range \"\xC3\x89abc\" 1 2]\n";
    let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join("source-encoding-2129.tcl");
    std::fs::write(&file, script).expect("fixture");
    let opt = |dialect: &str, encoding: &str| -> Vec<u8> {
        let output = tcl()
            .args(["opt", "--dialect", dialect, "--no-colour"])
            .args(["--source-encoding", encoding])
            .arg(&file)
            .output()
            .expect("tcl opt runs");
        assert!(output.status.success(), "{dialect} {encoding}: {output:?}");
        let end = output.stdout.iter().position(|&byte| byte == b'\n');
        output.stdout[..=end.expect("a line")].to_vec()
    };
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let auto: &[u8] = if dialect.starts_with("tcl9") {
            b"puts ab\n"
        } else {
            script
        };
        assert_eq!(opt(dialect, "auto"), auto, "{dialect}");
        assert_eq!(opt(dialect, "utf-8"), b"puts ab\n", "{dialect}");
        assert_eq!(opt(dialect, "iso8859-1"), b"puts \x89a\n", "{dialect}");
    }
    for (series, tclsh) in tclshs_from("8.4") {
        if series >= "9.0" {
            continue;
        }
        let run = |bytes: &[u8]| {
            std::fs::write(&file, bytes).expect("script");
            Command::new(&tclsh)
                .arg(&file)
                .env("LC_ALL", "C")
                .output()
                .expect("tclsh runs")
                .stdout
        };
        assert_eq!(run(b"puts \x89a\n"), run(script), "tclsh{series}");
    }
}

/// A rewrite the declared encoding cannot hold is refused, naming the
/// character, rather than written as something else.
#[test]
fn output_the_declared_encoding_cannot_write_is_refused() {
    let output = tcl()
        .args(["format", "--source-encoding", "iso8859-1"])
        .args(["--no-colour", "--source", "puts \u{416}"])
        .output()
        .expect("tcl format runs");
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("'\u{416}', which iso8859-1 cannot write"),
        "{stderr}"
    );
}

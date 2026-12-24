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

use crate::common::{RELEASES, run_tcl, run_tclsh_file, tcl, tclshs_from};
use crate::reports::{diagnostics_at, run_tclsh};
use crate::rewrite::{opt_under, rewrite_behaves_alike, statements_of};
use crate::scratch::scratch_workspace;
use std::path::Path;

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
        for_whose_body_writes_its_counter,
        "set n 0; for {set i 0} {$i < 3} {incr i} {set i [expr {$i + 1}]; incr n}",
        "$i == 4 && $n == 2",
        true
    );
    witness!(
        foreach_over_no_elements,
        "foreach x {} {}",
        "[info exists x]",
        false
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

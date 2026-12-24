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

//! The value-transfer design's `tcl opt` witnesses: what the shipped
//! binary rewrites, keeps and prints, under each release, against tclsh.

use crate::common::{RELEASES, tclshs_from};
use crate::reports::{assert_tclsh_output, diagnostics_at, run_tclsh};
use crate::rewrite::{opt_under, rewrite_behaves_alike, statements_of};

/// `tcl opt` keeps a store that a write trace a sourced file added may
/// observe: the file runs in the procedure's frame (#2142). With a
/// `trace.tcl` that traces `f`, tclsh 8.6.18 and 9.0.5 print `0`, `1` and
/// `boom`; deleting both stores left only `boom`. Without a source, an
/// overwritten store is still removed.
#[test]
fn opt_keeps_a_store_a_sourced_trace_observes() {
    let traced = "proc p {} {\n    source trace.tcl\n    set f 0\n    \
                  try {error boom} finally {set f 1}\n}\ncatch {p} m\nputs $m\n";
    let unsourced = "proc p {} {\n    set f 0\n    set f 1\n    puts $f\n}\np\n";
    for series in ["8.6", "9.0"] {
        let program = statements_of(&opt_under(traced, series));
        assert!(
            program.contains("set f 0") && program.contains("set f 1"),
            "{series}: {program}"
        );
        let program = statements_of(&opt_under(unsourced, series));
        assert!(
            !program.contains("set f 0") && program.contains("set f 1"),
            "{series}: {program}"
        );
    }
}

/// An unread source runs after the stores on the initial call, but can
/// replace `set` and reenter the procedure before that call finishes.
#[test]
fn opt_keeps_a_store_observed_by_a_reentrant_sourced_command() {
    let library = "if {![info exists ::reentered]} {\n\
        set ::reentered 1\n\
        rename ::set ::original_set\n\
        proc ::set {name value} {puts $value; uplevel 1 [list ::original_set $name $value]}\n\
        p\n}\n";
    assert_rewrites_keep(
        "8.4",
        &[("lib.tcl", library)],
        &[(
            "proc p {} {set f 0; set f 1; source lib.tcl}\np\n",
            "0\n1\n",
            "set f 0",
        )],
    );
}

/// The value a flattened `catch` script ends with is the result variable's, so
/// the store it ends with is not one nothing reads: `tcl opt` keeps `set v $c`
/// where the result is a parameter's, and a global, and prints under tclsh 8.4
/// to 9.1 what the original prints.
#[test]
fn opt_keeps_the_store_a_flattened_catch_returns() {
    let programs = [
        (
            "proc p {c} {\n    catch {set v $c} m\n    puts \"<$m>\"\n}\np 7\n",
            "<7>\n",
            "set v ",
        ),
        (
            "set g 0\nproc p {c} {\n    global g\n    catch {set v $c} g\n}\np 7\nputs $g\n",
            "7\n",
            "set v ",
        ),
    ];
    for (source, printed, kept) in programs {
        for (series, tclsh) in tclshs_from("8.4") {
            let optimised = opt_under(source, series);
            assert!(
                statements_of(&optimised).contains(kept),
                "tcl{series}:\n{optimised}"
            );
            for program in [source, optimised.as_str()] {
                assert_eq!(
                    run_tclsh(&tclsh, program),
                    Some((true, printed.to_owned())),
                    "tclsh{series}:\n{program}"
                );
            }
        }
    }
}

/// The programs of the design page's prefix rule through the shipped binary,
/// each in a procedure: a command that raises part-way leaves the stores
/// before its failure and nothing after — save `scan`, which goes on past
/// the array — and `tcl opt` keeps what each program prints under every
/// release from the first that has its command.
#[test]
fn opt_prints_what_tclsh_prints_for_the_prefix_programs() {
    let programs: [(&str, &str, &str, &str, &str); 10] = [
        (
            "set a old\n    array set b {k keep}",
            "lassign {new second} a b",
            "puts \"$a $b(k)\"",
            "new keep\n",
            "8.5",
        ),
        (
            "array set b {k keep}\n    set a old\n    set c old",
            "lassign {x y z} a b c",
            "puts \"$a $c\"",
            "x old\n",
            "8.5",
        ),
        (
            "array set b {k keep}\n    set a old",
            "foreach {a b} {new second} {set inside 1}",
            "puts \"$a [info exists inside]\"",
            "new 0\n",
            "8.4",
        ),
        (
            "array set b {k keep}\n    set a old",
            "scan {1 2} {%d %d} a b",
            "puts $a",
            "1\n",
            "8.4",
        ),
        (
            "array set a {k keep}\n    set b old",
            "scan {1 2} {%d %d} a b",
            "puts \"$a(k) $b\"",
            "keep 2\n",
            "8.4",
        ),
        (
            "array set b {k keep}\n    set a old",
            "regexp {(x)(y)} xy a b",
            "puts $a",
            "xy\n",
            "8.4",
        ),
        (
            "set p 1\n    set q 2",
            "unset p nosuch q",
            "puts \"[info exists p] $q\"",
            "0 2\n",
            "8.4",
        ),
        (
            "set x 1",
            "append x 2 [error boom]",
            "puts $x",
            "1\n",
            "8.4",
        ),
        (
            "set w 0",
            "set r [expr {1 + [error mid]}]",
            "puts [info exists r]",
            "0\n",
            "8.4",
        ),
        (
            "set x 1",
            "expr {[incr x] + [error mid]}",
            "puts $x",
            "2\n",
            "8.4",
        ),
    ];
    for (before, body, after, printed, first) in programs {
        let source =
            format!("proc p {{}} {{\n    {before}\n    catch {{{body}}} m\n    {after}\n}}\np\n");
        for (series, tclsh) in tclshs_from(first) {
            let optimised = opt_under(&source, series);
            for program in [source.as_str(), optimised.as_str()] {
                assert_eq!(
                    run_tclsh(&tclsh, program),
                    Some((true, printed.to_owned())),
                    "tclsh{series}:\n{program}"
                );
            }
        }
    }
}

/// #2141's programs through the shipped binary: a write nested in a braced
/// `expr` word is a write of the frame, so `tcl opt` forwards nothing past it
/// to the `puts $x` that follows a `puts` argument — `5` then `2` where it
/// printed `5` then `1` — and keeps the stores the expression reads, so the
/// optimised program neither raises `can't read "n"` nor answers 3 for
/// `[incr n] + [incr n]`; `tcl diag` calls neither store unused.
#[test]
fn opt_keeps_what_the_issue_2141_programs_read() {
    let programs = [
        (
            "set x 1\nputs [expr {$x + [incr x] + $x}]\nputs $x\n",
            "5\n2\n",
            "puts $x",
        ),
        (
            "set x 1\nputs [expr {$x + [set x 10] + $x}]\nputs $x\n",
            "21\n10\n",
            "puts $x",
        ),
        (
            "proc p {} {\n    set n 1\n    set r [expr {$n + [incr n]}]\n    return $r\n}\nputs [p]\n",
            "3\n",
            "set n 1",
        ),
        (
            "proc q {} {\n    set n 1\n    set r [expr {[incr n] + [incr n]}]\n    return $r\n}\nputs [q]\n",
            "5\n",
            "set n 1",
        ),
    ];
    for (source, printed, kept) in programs {
        for (series, tclsh) in tclshs_from("8.4") {
            let optimised = opt_under(source, series);
            assert!(
                statements_of(&optimised).contains(kept),
                "tcl{series}:\n{optimised}"
            );
            for program in [source, optimised.as_str()] {
                assert_eq!(
                    run_tclsh(&tclsh, program),
                    Some((true, printed.to_owned())),
                    "tclsh{series}:\n{program}"
                );
            }
        }
        let found = diagnostics_at(source, "tcl8.6", &[]);
        assert!(
            !found.iter().any(|(_, _, code)| code == "W211"),
            "no store is unused: {found:?}\n{source}"
        );
    }
}

/// Run `source` and its `opt` rewrite under the reference tclsh of each of
/// `releases`: both print `printed`.
fn both_print(source: &str, releases: &[&str], printed: &str) {
    let tclshs = tclshs_from("8.4");
    for (series, tclsh) in tclshs
        .iter()
        .filter(|(series, _)| releases.contains(series))
    {
        let optimised = statements_of(&opt_under(source, series));
        for program in [source, optimised.as_str()] {
            assert_eq!(
                run_tclsh(tclsh, program),
                Some((true, printed.to_owned())),
                "tclsh{series}:\n{program}"
            );
        }
    }
}

/// tclsh 8.5.19 to 9.1.0 print 2^64 as `1.844674407370955e+19`, which reads
/// back as 2^64 - 2048, so the folder writes no literal for it: `entier` of
/// the stored value is still 18446744073709551616, and the printed double is
/// still tclsh's own spelling.
#[test]
fn opt_writes_no_literal_for_a_double_whose_spelling_does_not_read_back() {
    let source = "set x [expr {2.0**64}]\nputs [expr {entier($x)}]\nputs [expr {2.0**64}]\n";
    for series in ["8.5", "8.6", "9.0", "9.1"] {
        let optimised = statements_of(&opt_under(source, series));
        assert!(
            !optimised.contains("e+19"),
            "tcl{series}: a lossy literal was written\n{optimised}"
        );
    }
    both_print(
        source,
        &["8.5", "8.6", "9.0", "9.1"],
        "18446744073709551616\n1.844674407370955e+19\n",
    );
}

/// A script that sets `tcl_precision` changes how 8.4 to 8.6 print a double
/// (9.0 removed the variable): the folder spells no computed double there,
/// and folds as before under 9.0 and 9.1.
#[test]
fn opt_spells_no_double_where_the_script_sets_tcl_precision() {
    let source = "set tcl_precision 6\nset a [expr {1.5 * 2}]\nputs $a\nputs [expr {1.0/3}]\n";
    for series in ["8.4", "8.5", "8.6"] {
        let optimised = statements_of(&opt_under(source, series));
        assert!(
            !optimised.contains("puts 3.0") && !optimised.contains("0.3333"),
            "tcl{series}: a double folded under a script-set precision\n{optimised}"
        );
    }
    for series in ["9.0", "9.1"] {
        let optimised = statements_of(&opt_under(source, series));
        assert!(optimised.contains("puts 3.0"), "tcl{series}:\n{optimised}");
    }
    for (series, tclsh) in tclshs_from("8.4") {
        let optimised = statements_of(&opt_under(source, series));
        assert_eq!(
            run_tclsh(&tclsh, source),
            run_tclsh(&tclsh, &optimised),
            "tclsh{series}:\n{optimised}"
        );
    }
    // A name the program computes may be `tcl_precision` too.
    let computed = "set v tcl_\nappend v precision\nset $v 6\nputs [expr {1.5 * 2}]\n";
    let optimised = statements_of(&opt_under(computed, "8.6"));
    assert!(!optimised.contains("puts 3.0"), "{optimised}");
}

/// tclsh 8.4.20 and 8.5.19 print a computed `INT64_MIN` as `-8`
/// (`TclFormatInt`), so the folder leaves the computation for the program's
/// own runtime there; 8.6 onward print the digits, which the folder writes.
#[test]
fn opt_writes_no_literal_for_int64_min_where_the_release_prints_minus_eight() {
    let source = "puts [expr {-9223372036854775807 - 1}]\n\
                  puts [string length [expr {~9223372036854775807}]]\n\
                  proc h {} {return [expr {int(-9223372036854775808.0)}]}\nputs [h]\n";
    for series in ["8.4", "8.5"] {
        let optimised = statements_of(&opt_under(source, series));
        assert!(
            !optimised.contains("9223372036854775808\n") && !optimised.contains("puts 20"),
            "tcl{series}: folded the digits\n{optimised}"
        );
    }
    for series in ["8.6", "9.0", "9.1"] {
        let optimised = statements_of(&opt_under(source, series));
        assert!(
            optimised.contains("puts -9223372036854775808"),
            "tcl{series}:\n{optimised}"
        );
    }
    for (series, tclsh) in tclshs_from("8.4") {
        let printed = if series < "8.6" {
            "-8\n2\n-8\n"
        } else {
            "-9223372036854775808\n20\n-9223372036854775808\n"
        };
        let optimised = statements_of(&opt_under(source, series));
        for program in [source, optimised.as_str()] {
            assert_eq!(
                run_tclsh(&tclsh, program),
                Some((true, printed.to_owned())),
                "tclsh{series}:\n{program}"
            );
        }
    }
}

/// The one-word `set y` reads `y`, so the store feeding it is live (#2264):
/// `proc p {} { set y 5; set y }` returns 5 under tclsh 8.4 to 9.1, and `tcl
/// opt` keeps `set y 5` rather than leaving a getter that raises. `tcl diag`
/// draws no W211 on that store, and W210 on a getter nothing set.
#[test]
fn opt_keeps_the_store_a_one_word_set_reads() {
    let programs = [
        ("proc p {} { set y 5; set y }\nputs [p]\n", "5\n"),
        (
            "proc p {} { set y 5; set y; return ok }\nputs [p]\n",
            "ok\n",
        ),
        ("proc p {} { set {$x} 5; set {$x} }\nputs [p]\n", "5\n"),
        ("proc p {} { set y 5; ::set y }\nputs [p]\n", "5\n"),
        ("proc p {} { set y 5; if {1} { set y } }\nputs [p]\n", "5\n"),
        ("proc p {} { set y 5; incr y }\nputs [p]\n", "6\n"),
        ("proc p {n} { set y 5; set $n }\nputs [p y]\n", "5\n"),
        // A computed key of a bareword array reads the array, so every
        // element store stays live (S14).
        ("proc p {k} { set a(x) 1; set a($k) }\nputs [p x]\n", "1\n"),
        (
            "proc p {k} { set a(x) 1; set a([string trim $k]) }\nputs [p x]\n",
            "1\n",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for (source, printed) in programs {
            assert_eq!(
                run_tclsh(&tclsh, source),
                Some((true, printed.to_owned())),
                "tclsh{series}:\n{source}"
            );
            rewrite_behaves_alike(source, series, &tclsh);
        }
        let dialect = format!("tcl{series}");
        let found = diagnostics_at(programs[0].0, &dialect, &[]);
        assert!(
            !found.iter().any(|(_, _, code)| code == "W211"),
            "{dialect}: {found:?}"
        );
        let computed = diagnostics_at(programs[7].0, &dialect, &[]);
        assert!(
            !computed.iter().any(|(_, _, code)| code == "W211"),
            "{dialect}: {computed:?}"
        );
        let unused = diagnostics_at("proc q {} { set unused 5; return ok }\n", &dialect, &[]);
        assert!(
            unused.iter().any(|(_, _, code)| code == "W211"),
            "{dialect}: {unused:?}"
        );
        let missing = diagnostics_at("proc p {} { set missing }\n", &dialect, &[]);
        assert!(
            missing.iter().any(|(_, _, code)| code == "W210"),
            "{dialect}: {missing:?}"
        );
    }
}

/// 8.5's `format %d` takes its digits from that same spelling, so the folder
/// writes `-8` for a literal `INT64_MIN` there and the digits elsewhere
/// (#2485).
#[test]
fn opt_formats_int64_min_as_the_release_formats_it() {
    let source = "puts [format %d -9223372036854775808]\n\
                  puts [format \"%05d %x\" -9223372036854775808 -9223372036854775808]\n";
    let digits = "puts -9223372036854775808\nputs {-9223372036854775808 8000000000000000}";
    for (series, folded) in [
        ("8.4", digits),
        ("8.5", "puts -8\nputs {-0008 8000000000000000}"),
        ("8.6", digits),
        ("9.0", "puts 0\nputs {00000 0}"),
    ] {
        let optimised = statements_of(&opt_under(source, series));
        assert!(optimised.contains(folded), "tcl{series}:\n{optimised}");
    }
    for (series, tclsh) in tclshs_from("8.4") {
        let optimised = statements_of(&opt_under(source, series));
        assert_eq!(
            run_tclsh(&tclsh, &optimised),
            run_tclsh(&tclsh, source),
            "tclsh{series}:\n{optimised}"
        );
    }
}

/// A procedure a condition calls with a variable's name reads and writes
/// that variable through `upvar` (#2415): `if {[bump n] == 2}` sees the `1`
/// stored before it under tclsh 8.4 to 9.1, so `tcl opt` keeps `set n 1` and
/// `tcl diag` reports no W220 on it. The same holds for a callee in a `catch`
/// script, in a condition or a command's words.
#[test]
fn opt_keeps_the_store_an_upvar_callee_reads_in_a_condition() {
    const BUMP: &str = "proc bump {name {by 1}} {upvar 1 $name v; incr v $by}\n";
    let programs = [
        (
            "set n 1\nif {[bump n] == 2} {puts yes} else {puts no}\nputs $n\n",
            "yes\n2\n",
        ),
        (
            "proc p {} {\n    set m 1\n    if {[bump m] == 2} {puts yes} else {puts no}\n    puts $m\n}\np\n",
            "yes\n2\n",
        ),
        (
            "set a 1\nset b 5\nif {[bump a] == 2 && [bump b] == 6} {puts yes}\nputs \"$a $b\"\n",
            "yes\n2 6\n",
        ),
        (
            "proc twice {name} {upvar 1 $name w; bump w; bump w}\nset n 1\nif {[twice n] == 3} {puts yes}\nputs $n\n",
            "yes\n3\n",
        ),
        (
            "set n 1\nif {[catch {bump n} msg]} {puts err} else {puts ok}\nputs $n\n",
            "ok\n2\n",
        ),
        (
            "set n 1\nset r [catch {bump n} msg]\nputs \"$r $n\"\n",
            "0 2\n",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        let dialect = format!("tcl{series}");
        for (program, printed) in programs {
            let source = format!("{BUMP}{program}");
            assert_eq!(
                run_tclsh(&tclsh, &source),
                Some((true, printed.to_owned())),
                "tclsh{series}:\n{source}"
            );
            rewrite_behaves_alike(&source, series, &tclsh);
            let found = diagnostics_at(&source, &dialect, &[]);
            assert!(
                !found.iter().any(|(_, _, code)| code == "W220"),
                "{dialect}: {source}\n{found:?}"
            );
        }
    }
    // `incr` refuses the string, so `catch` returns 1 and the store is what
    // the program prints last.
    let refused = format!("{BUMP}set n foo\nif {{[catch {{bump n}} msg]}} {{puts err}}\nputs $n\n");
    for (series, tclsh) in tclshs_from("8.4") {
        assert_eq!(
            run_tclsh(&tclsh, &refused),
            Some((true, "err\nfoo\n".to_owned()))
        );
        rewrite_behaves_alike(&refused, series, &tclsh);
    }
}

/// A `foreach` or `lmap` list word substitutes once, before the loop binds
/// its variables, and what it writes or unsets is the frame's (#2262):
/// `foreach v [incr n] {}` leaves `n` at 2 under tclsh 8.4 to 9.1, so `tcl
/// opt` keeps `puts $n` rather than folding the stale 1. A braced list word
/// substitutes nothing.
#[test]
fn opt_preserves_variable_effects_of_foreach_list_words() {
    let increment = "proc p {} { set n 1; foreach v [incr n] {}; puts $n }\np\n";
    let unbind = "proc q {} { set x 1; foreach v [unset x] {}; puts [info exists x] }\nq\n";
    let pairs = "proc p {} { set n 1; foreach a [incr n] b [incr n] {}; puts $n }\np\n";
    let literal = "proc p {} { set n 1; foreach v {[incr n]} {}; puts $n }\np\n";
    let top_level = "set n 1\nforeach v [incr n] {}\nputs $n\n";
    for (series, tclsh) in tclshs_from("8.4") {
        for (source, expected) in [
            (increment, "2"),
            (unbind, "0"),
            (pairs, "3"),
            (literal, "1"),
            (top_level, "2"),
        ] {
            assert_eq!(
                run_tclsh(&tclsh, source),
                Some((true, format!("{expected}\n"))),
                "tclsh{series}:\n{source}"
            );
            rewrite_behaves_alike(source, series, &tclsh);
        }
    }
    let lmap = "proc p {} { set n 1; lmap v [incr n] {}; puts $n }\np\n";
    for (series, tclsh) in tclshs_from("8.6") {
        assert_eq!(run_tclsh(&tclsh, lmap), Some((true, "2\n".to_owned())));
        rewrite_behaves_alike(lmap, series, &tclsh);
    }
    let rewritten = statements_of(&opt_under(increment, "8.6"));
    assert!(!rewritten.contains("puts 1"), "{rewritten}");
}

/// A computed command word may name `rename`, so a statement whose head is
/// `$cmd`, `{*}$cmd` or `${ns}::rename` (`::rename` where `ns` is empty)
/// leaves `expr` untrusted as an embedded `[$cmd]` does, and O115 keeps the
/// nested `expr` (#2218).
#[test]
fn opt_keeps_the_nested_expr_a_computed_head_may_rebind() {
    const DOUBLE: &str = "proc double_expr {x} {\n    return [expr {[expr {$x * 2}]}]\n}\n";
    const SHADOW: &str = "proc shadow {e} {return \"<$e>\"}\n";
    let programs = [
        (
            "8.4",
            "proc g {a b c} { $a $b $c }\ng rename ::expr ::realexpr\ng rename ::shadow ::expr\n",
        ),
        (
            "8.5",
            "proc g {cmd} { {*}$cmd }\ng {rename ::expr ::realexpr}\ng {rename ::shadow ::expr}\n",
        ),
        (
            "8.5",
            "set c {rename ::expr ::realexpr}\n{*}$c\nset c {rename ::shadow ::expr}\n{*}$c\n",
        ),
        (
            "8.4",
            "proc g {ns} { ${ns}::rename ::expr ::realexpr; ${ns}::rename ::shadow ::expr }\ng {}\n",
        ),
        (
            "8.4",
            "set ns {}\n${ns}::rename ::expr ::realexpr\n${ns}::rename ::shadow ::expr\n",
        ),
    ];
    for (first, rebinds) in programs {
        let source = format!("{DOUBLE}{SHADOW}{rebinds}puts [double_expr 3]\n");
        for (series, tclsh) in tclshs_from(first) {
            rewrite_behaves_alike(&source, series, &tclsh);
        }
    }
    let uncalled = format!("{DOUBLE}proc g {{cmd}} {{ $cmd }}\n");
    let report = opt_under(&uncalled, "8.6");
    assert!(!report.contains("O115"), "{report}");
}

/// `tcl opt` sees one file, and any script that sources the file can call its
/// procedures afterwards, so no parameter takes the file's own calls' value
/// (#2134, #2522). Each case is a file and a later caller it cannot see: the
/// rewrite followed by that caller runs as the original followed by it does.
#[test]
fn opt_seeds_no_parameter_a_later_caller_can_pass() {
    let cases = [
        (
            "proc bump {name} {\n upvar 1 $name v\n incr v\n}\nset n 1\nbump n\n",
            "set m 8\nbump m\nputs \"$n $m\"\n",
        ),
        (
            "proc p {a} {if {$a} {return 1}; return 2}\nputs [p 0]\n",
            "puts [p 1]\n",
        ),
        (
            "proc up {name k} {upvar 1 $name v; incr v; if {$k > 1} {up v [expr {$k - 1}]}}\n",
            "set a 0\nup a 3\nputs $a\n",
        ),
        (
            "proc up {n} {if {$n} {return nonzero}; relay 0}\nproc relay {n} {up $n}\n",
            "puts [relay 1]\n",
        ),
        (
            "proc a {x} {if {$x} {return yes}; return no}\nproc b {} {a 0}\n",
            "puts [a 1]\n",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for (file, later) in cases {
            let optimised = statements_of(&opt_under(file, series));
            assert_eq!(
                run_tclsh(&tclsh, &format!("{file}{later}")),
                run_tclsh(&tclsh, &format!("{optimised}\n{later}")),
                "tclsh{series}:\n{file}---\n{optimised}"
            );
        }
    }
    let bump = statements_of(&opt_under(cases[0].0, "9.0"));
    assert!(bump.contains("upvar 1 $name v"), "{bump}");
}

#[test]
fn opt_preserves_procedure_binding_at_each_call() {
    let cases = [
        (
            "builtin before and after replacement",
            "proc p {} { set x [string range foobar 0 2]; return $x }\nputs [p]\nproc string {args} { return SHADOW }\nputs [p]\n",
            "foo\nSHADOW\n",
            None,
        ),
        (
            "rooted builtin before and after replacement",
            "proc p {} {set x [::string range foobar 0 2]; return $x}\nputs [p]\nproc string {args} {return SHADOW}\nputs [p]\n",
            "foo\nSHADOW\n",
            None,
        ),
        (
            "global builtin before namespace replacement",
            "namespace eval ops {proc p {} {set x [string range foobar 0 2]; return $x}}\nputs [ops::p]\nproc ops::string {args} {return SHADOW}\nputs [ops::p]\n",
            "foo\nSHADOW\n",
            None,
        ),
        (
            "failed redefinition",
            "proc p {} {set x [string range foobar 0 2]; return $x}\nputs [catch {proc string {{name x y}} {return SHADOW}}]\nputs [p]\n",
            "1\nfoo\n",
            None,
        ),
        (
            "replacement already installed",
            "proc string {args} {return SHADOW}\nproc p {} {set x [string range foobar 0 2]; return $x}\nputs [p]\nputs [p]\n",
            "SHADOW\nSHADOW\n",
            None,
        ),
        (
            "fully qualified noncollision",
            "namespace eval ops {proc string {args} {return LOCAL}}\nputs [::ops::string range foobar 0 2]\n",
            "LOCAL\n",
            Some("puts LOCAL"),
        ),
        (
            "ordinary pure procedure",
            "proc answer {} {return 42}\nputs [answer]\n",
            "42\n",
            Some("puts 42"),
        ),
        (
            "nested call before definition",
            "proc p {} {set x [answer]; return $x}\nputs [catch {p}]\nproc answer {} {return 42}\nputs [p]\n",
            "1\n42\n",
            None,
        ),
        (
            "global procedure before later namespace definition",
            "proc answer {} {return GLOBAL}\nnamespace eval ops {proc p {} {set x [answer]; return $x}}\nputs [ops::p]\nproc ops::answer {} {return LOCAL}\nputs [ops::p]\n",
            "GLOBAL\nLOCAL\n",
            None,
        ),
        (
            "namespace shadow can be absent",
            "proc answer {} {return GLOBAL}\nnamespace eval ops {proc p {} {set x [answer]; return $x}}\nputs [ops::p]\nif {[pid] < 0} {proc ops::answer {} {return LOCAL}}\nputs [ops::p]\n",
            "GLOBAL\nGLOBAL\n",
            None,
        ),
        (
            "namespace shadow can be installed",
            "proc answer {} {return GLOBAL}\nnamespace eval ops {proc p {} {set x [answer]; return $x}}\nputs [ops::p]\nif {[pid] > 0} {proc ops::answer {} {return LOCAL}}\nputs [ops::p]\n",
            "GLOBAL\nLOCAL\n",
            None,
        ),
    ];
    let witnesses = tclshs_from("8.4");
    for (label, source, expected, required_fold) in cases {
        for series in RELEASES {
            let optimised = opt_under(source, series);
            if let Some(required) = required_fold {
                assert!(
                    statements_of(&optimised).contains(required),
                    "{label} tcl{series}: expected {required}\n{optimised}"
                );
            }
            if let Some((_, tclsh)) = witnesses.iter().find(|(release, _)| *release == series) {
                for program in [source, optimised.as_str()] {
                    assert_tclsh_output(tclsh, program, expected, &format!("{label} tcl{series}"));
                }
            }
        }
    }
}

#[test]
fn opt_preserves_local_registry_command_over_global_procedure() {
    let source = concat!(
        "namespace eval ::mathop {proc + args {return SHADOW}}\n",
        "namespace eval ::tcl {proc proof {} {set v [mathop::+ 40 2]; return $v}}\n",
        "puts [::tcl::proof]\n",
    );
    for (release, tclsh) in tclshs_from("8.4") {
        let expected = if release == "8.4" { "SHADOW\n" } else { "42\n" };
        let optimised = opt_under(source, release);
        for program in [source, optimised.as_str()] {
            assert_tclsh_output(&tclsh, program, expected, &format!("tcl{release}"));
        }
    }
}

/// #2430: `string cat` raises before 8.6, so neither its value nor
/// anything computed from it propagates under 8.5; 8.6 folds the chain.
#[test]
fn opt_does_not_propagate_the_result_of_an_unavailable_subcommand() {
    let source = "proc p {} {
    set x [string cat a b c]
    set y [string length $x]
    return $y
}
puts [p]
";
    let unavailable = statements_of(&opt_under(source, "8.5"));
    assert!(
        unavailable.contains("set x [string cat a b c]"),
        "{unavailable}"
    );
    assert!(
        unavailable.contains("set y [string length $x]"),
        "{unavailable}"
    );
    assert!(unavailable.contains("return $y"), "{unavailable}");

    let available = statements_of(&opt_under(source, "8.6"));
    assert!(available.contains("set x abc"), "{available}");
    assert!(available.contains("set y 3"), "{available}");
    assert!(available.contains("return 3"), "{available}");
}

/// tclsh 8.4.20 raises on a double literal outside the double range
/// (`4.9e-324`: `floating-point value too large to represent`) and on
/// reading a subnormal back from text (`set x 1e-310; expr {$x * 1}`), but
/// computes and prints a subnormal (`1e-300 * 1e-10` is `1e-310`). Each
/// program's rewrite under 8.4 behaves as the program does, and a computed
/// subnormal is not written as a literal 8.4 cannot read back.
#[test]
fn opt_under_8_4_keeps_what_its_double_range_decides() {
    let programs = [
        "puts [expr {4.9e-324}]\n",
        "puts [expr {1e-310 * 1}]\n",
        "set x 1e-310\nputs [expr {$x * 1}]\n",
        "set y [expr {1e-300 * 1e-10}]\nputs [expr {$y * 1}]\n",
        "puts [expr {1e-400}]\n",
    ];
    for source in programs {
        let optimised = statements_of(&opt_under(source, "8.4"));
        assert!(!optimised.contains("set y 1e-310"), "{optimised}");
        for (series, tclsh) in tclshs_from("8.4").iter().filter(|(s, _)| *s == "8.4") {
            rewrite_behaves_alike(source, series, tclsh);
        }
    }
}

/// `format %g` is C's `%g` at its own default precision, which
/// `tcl_precision` never reaches: after `set tcl_precision 3`, tclsh 8.4.20
/// to 9.1.0 all print `format %g 1.23456` as `1.23456`, while a computed
/// double's own string rep (`format %s [expr {...}]`) is `1.23` through 8.6.
/// So the folder still folds the first and leaves the second under 8.4 to
/// 8.6.
#[test]
fn opt_folds_format_g_whatever_tcl_precision_holds() {
    let source = "set tcl_precision 3\nputs [format %g 1.23456]\n\
                  puts [format %s [expr {1.23456 * 1}]]\n";
    for series in RELEASES {
        let optimised = statements_of(&opt_under(source, series));
        assert!(
            optimised.contains("puts 1.23456\n"),
            "tcl{series}:\n{optimised}"
        );
        if series < "9.0" {
            assert!(
                optimised.contains("[expr {1.23456 * 1}]"),
                "tcl{series}:\n{optimised}"
            );
        }
    }
    for (series, tclsh) in tclshs_from("8.4") {
        rewrite_behaves_alike(source, series, &tclsh);
    }
}

/// A typed update can call a shadowing procedure with observable effects
/// even when its destination appears dead to the optimiser (C199).
#[test]
fn opt_keeps_updates_with_rebound_command_heads() {
    let programs = [
        (
            "proc incr {args} {puts side; return 0}\n\
             proc go {} {set y 0; incr y}\ngo\nincr z\nputs done\n",
            true,
            "side\nside\ndone\n",
        ),
        (
            "proc incr {args} {puts side; return 0}\n\
             proc go {} {set y 0; incr y; return}\ngo\n",
            true,
            "side\n",
        ),
        (
            "namespace eval ns {\n    proc incr {args} {puts side; return 0}\n\
                 proc go {} {set y 0; incr y; return}\n}\nns::go\nputs done\n",
            true,
            "side\ndone\n",
        ),
        (
            "proc incr {args} {rename bump {}; proc bump {name} {upvar 1 $name v; set v 7}; return 0}\n\
             proc bump {name} {upvar 1 $name v; set v [expr {$v + 1}]}\n\
             proc c {} {set x 0; bump x; return $x}\n\
             proc go {} {set y 0; incr y}\ngo\nputs [c]\n",
            true,
            "7\n",
        ),
        (
            "proc incr {args} {interp alias {} bump {} set x 5; return 0}\n\
             proc bump {name} {upvar 1 $name v; set v [expr {$v + 1}]}\n\
             proc c {} {set x 0; bump x; return $x}\nincr y\nputs [c]\n",
            false,
            "",
        ),
    ];
    let builtin = "proc go {} {set y 0; incr y; return}\ngo\nputs done\n";
    for (series, tclsh) in tclshs_from("8.4") {
        for (program, succeeds, output) in programs {
            assert_eq!(
                run_tclsh(&tclsh, program),
                Some((succeeds, output.to_owned())),
                "tclsh{series}:\n{program}"
            );
            rewrite_behaves_alike(program, series, &tclsh);
        }
        let optimised = rewrite_behaves_alike(builtin, series, &tclsh);
        assert!(!optimised.contains("incr y"), "tclsh{series}:\n{optimised}");
    }
}

/// An unloaded library command can call a replacement handler that writes
/// the calling procedure's frame (C188).
#[test]
fn opt_keeps_caller_writes_from_a_rebound_autoload_handler() {
    let source = "rename unknown _unknown\n\
        proc unknown {args} {uplevel 1 {set x 99}; return}\n\
        proc p {} {set x 1; array set a {k v}; parray a; return $x}\n\
        puts [p]\n";
    let default_handler = "proc p {} {set x 1; array set a {k v}; parray a; return $x}\n\
        puts [p]\n";
    let already_loaded = format!("auto_load parray\n{source}");
    both_print(source, &RELEASES, "99\n");
    both_print(&already_loaded, &RELEASES, "a(k) = v\n1\n");
    both_print(default_handler, &RELEASES, "a(k) = v\n1\n");
}

/// A `return`, `break` or error completion inside a command substitution
/// leaves the script the substitution runs in; it gives the enclosing
/// command no value (#2394). `tcl opt` keeps each such substitution, at the
/// top level and in a procedure, nested in a builtin or list-built, and no
/// call folds to the `return` after it, however the `return` is spelled or
/// preceded. tclsh 8.4 to 9.1 print and exit alike before and after: a
/// procedure returns 7, the error reaches `catch`, and `break` ends the loop.
#[test]
fn opt_folds_no_substitution_that_leaves_its_script() {
    let programs = [
        (
            "proc p {} {set x [string length [return 7]]; return 2}\nputs [p]\n",
            "[return 7]",
        ),
        (
            "proc p {} {set x [return 7]; return 2}\nputs [p]\n",
            "[return 7]",
        ),
        (
            "proc p {} {puts [string length [return 7]]; return 2}\nputs [p]\n",
            "[return 7]",
        ),
        (
            "proc p {} {set x [list [return -code ok 7]]; return 2}\nputs [p]\n",
            "[return -code ok 7]",
        ),
        (
            "proc p {} {set x [string length [return -code error boom]]; return 2}\n\
             puts [catch {p} m]; puts $m\n",
            "[return -code error boom]",
        ),
        (
            "foreach i {1 2} {set x [string length [break]]; puts $i}\nputs done\n",
            "[break]",
        ),
        (
            "proc p {} {set x [expr {[set y 0; return 7] + 1}]; return 2}\nputs [p]\n",
            "puts [p]",
        ),
        (
            "proc p {} {set x [expr {[::return 7] + 1}]; return 2}\nputs [p]\n",
            "puts [p]",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for (source, kept) in programs {
            let optimised = rewrite_behaves_alike(source, series, &tclsh);
            assert!(
                optimised.contains(kept),
                "tcl{series}: {kept} is folded\n{source}\n---\n{optimised}"
            );
        }
    }
}

/// A file a program sources that defines `peek`, a command the module cannot
/// see that reads its caller's `s`.
const PEEK_LIB: &str = "proc peek {} {uplevel 1 {puts P$s}}\n";

/// A file a program sources that traces writes to `f` in the frame that
/// sources it, printing each value stored.
const WRITE_TRACE: &str =
    "trace add variable f write {apply {{n1 n2 op} {upvar 1 $n1 v; puts T$v}}}\n";

/// Run `script` under `tclsh` from a fresh directory holding `files`, so a
/// relative `source` finds them.
fn run_tclsh_beside(tclsh: &str, script: &str, files: &[(&str, &str)]) -> Option<(bool, String)> {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "value-transfers-cli-beside-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).ok()?;
    for (name, text) in files {
        std::fs::write(dir.join(name), text).ok()?;
    }
    std::fs::write(dir.join("main.tcl"), script).ok()?;
    let output = std::process::Command::new(tclsh)
        .arg("main.tcl")
        .current_dir(&dir)
        .env("LC_ALL", "C.UTF-8")
        .output();
    let _ = std::fs::remove_dir_all(&dir);
    let output = output.ok()?;
    Some((
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
    ))
}

/// Each `(program, printed, kept)`: `tcl opt` keeps the text `kept` under
/// every release from `first`, and the program and its rewrite print
/// `printed` under each reference interpreter, beside `files`.
fn assert_rewrites_keep(first: &str, files: &[(&str, &str)], programs: &[(&str, &str, &str)]) {
    for &(program, _, kept) in programs {
        for series in RELEASES.iter().filter(|&&series| series >= first) {
            let optimised = statements_of(&opt_under(program, series));
            assert!(
                optimised.contains(kept),
                "tcl{series} lost {kept:?}:\n{program}\n---\n{optimised}"
            );
        }
    }
    for (series, tclsh) in tclshs_from(first) {
        for &(program, printed, _) in programs {
            let optimised = statements_of(&opt_under(program, series));
            for text in [program, optimised.as_str()] {
                assert_eq!(
                    run_tclsh_beside(&tclsh, text, files),
                    Some((true, printed.to_owned())),
                    "tclsh{series}:\n{text}"
                );
            }
        }
    }
}

/// #2305: at the top level `x` and `::x` name one variable, so a read of
/// `$::x` observes `set x 1`. Sinking the store into the branch that reads
/// `$x` left the other spelling reading no variable.
#[test]
fn opt_keeps_a_store_a_root_frame_peer_reads() {
    assert_rewrites_keep(
        "8.4",
        &[],
        &[
            (
                "set x 1\nif {[llength $argv] == 9} {puts $x}\nputs $::x\n",
                "1\n",
                "set x 1\nif",
            ),
            (
                "set x 1\nif {[llength $argv] == 9} {puts $x} else {puts $::x}\n",
                "1\n",
                "set x 1\nif",
            ),
        ],
    );
}

/// A store another frame or another name of the same cell observes is not
/// moved into a branch (#2415): an `upvar` callee in the condition reads it,
/// a `global` makes it the program's, and `upvar 0` gives it a second name.
#[test]
fn opt_keeps_a_store_an_alias_observes() {
    assert_rewrites_keep(
        "8.4",
        &[],
        &[
            (
                "proc show {n} {upvar 1 $n v; return $v}\n\
                 proc p {} {set x 1; if {[show x] eq \"9\"} {puts $x}; puts done}\np\n",
                "done\n",
                "set x 1; if",
            ),
            (
                "proc p {} {global x; set x 1; if {[llength $::argv] == 9} {puts $x}}\n\
                 p\nputs $x\n",
                "1\n",
                "set x 1; if",
            ),
            (
                "proc p {} {upvar 0 s t; set s 1\n\
                 if {[llength $::argv] == 9} {puts $s} else {puts $t}}\np\n",
                "1\n",
                "set s 1\nif",
            ),
        ],
    );
}

/// A store only code the module cannot see reads survives: `peek`, defined
/// in a sourced file, reads the caller's `s` through `uplevel`, and a write
/// trace a sourced file adds prints every value stored to `f`, so neither
/// sinking the store nor folding an `append` chain into one store is sound.
#[test]
fn opt_keeps_a_store_only_unseen_code_reads() {
    assert_rewrites_keep(
        "8.4",
        &[("lib.tcl", PEEK_LIB)],
        &[(
            "source lib.tcl\nproc p {} {set s 1; if {[peek] eq \"9\"} {puts $s}}\np\n",
            "P1\n",
            "set s 1; if",
        )],
    );
    assert_rewrites_keep(
        "8.5",
        &[("trace.tcl", WRITE_TRACE)],
        &[
            (
                "proc p {} {source trace.tcl; set f 1\n\
                 if {[llength $::argv] == 9} {puts $f}}\np\n",
                "T1\n",
                "set f 1\nif",
            ),
            (
                "proc p {} {source trace.tcl; set f a; append f b; puts $f}\np\n",
                "Ta\nTab\nab\n",
                "set f a; append f b",
            ),
            (
                "source trace.tcl\nset f a\nappend f b\nputs $f\n",
                "Ta\nTab\nab\n",
                "set f a\nappend f b",
            ),
        ],
    );
}

/// #2953: an unread source can replace the `set` that a later procedure
/// invokes. The optimiser keeps the earlier store for either library.
#[test]
fn opt_keeps_stores_after_an_unread_source() {
    let program = "source lib.tcl\nproc p {} {set s 1; set s 2; peek}\np\n";
    let ordinary = "proc peek {} {upvar 1 s v; puts $v}\n";
    let rebound = format!(
        "rename ::set ::original_set\n\
         proc ::set {{name args}} {{\n\
             if {{[llength $args] == 1}} {{puts [lindex $args 0]}}\n\
             uplevel 1 [linsert $args 0 ::original_set $name]\n\
         }}\n{ordinary}"
    );
    for (series, tclsh) in tclshs_from("8.4") {
        for (library, expected) in [(rebound.as_str(), "1\n2\n2\n"), (ordinary, "2\n")] {
            let files = [("lib.tcl", library)];
            let original = run_tclsh_beside(&tclsh, program, &files);
            assert_eq!(original, Some((true, expected.to_owned())), "tclsh{series}");
            for profile in ["full", "aggressive"] {
                let optimised =
                    statements_of(&crate::rewrite::opt_under_profile(program, series, profile));
                assert_eq!(
                    run_tclsh_beside(&tclsh, &optimised, &files),
                    original,
                    "tclsh{series} {profile}:\n{optimised}"
                );
                assert!(optimised.contains("set s 1"), "{optimised}");
            }
        }
    }
}

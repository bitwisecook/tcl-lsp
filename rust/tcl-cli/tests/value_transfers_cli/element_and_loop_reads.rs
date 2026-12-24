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

//! Reads of array elements, loop variables and caller-frame writes, and the loops whose bound is proven.

use super::pack_completion_surfaces::scratch_workspace;
use super::*;

/// A `foreach` or `lmap` over a list the rung proves empty binds nothing, so
/// a read after it is read before set — from the same fact that folds
/// `[info exists x]` there (#2441); a loop that may run, and a name bound
/// before the loop, stay clean.
#[test]
fn diag_reads_the_variable_of_a_loop_over_an_empty_list() {
    let w210_lines = |source: &str, dialect: &str| -> Vec<u64> {
        diagnostics_at(source, dialect, &[])
            .into_iter()
            .filter_map(|(line, _, code)| (code == "W210").then_some(line))
            .collect()
    };
    let in_proc = |body: &str| format!("proc p {{c l}} {{\n    {body}\n}}\np 0 a\n");
    for dialect in ["tcl8.6", "tcl9.0"] {
        let report = "proc p {} {\n    foreach x {} {}\n    if {[info exists x]} { puts yes }\n    \
                      puts $x\n}\nforeach y {} {}\nputs $y\n";
        assert_eq!(w210_lines(report, dialect), [4, 7], "{dialect}: {report}");
        for (body, expected) in [
            ("foreach x {} {}; puts $x", &[2][..]),
            ("lmap x {} {}; puts $x", &[2]),
            ("foreach {x y} {} {}; puts $y", &[2]),
            ("set e {}; foreach x $e {}; puts $x", &[2]),
            ("foreach x {} {}; if {$c} {set x 1}; puts $x", &[2]),
            ("set x 1; foreach x {} {}; puts $x", &[]),
            ("foreach x {a} {}; puts $x", &[]),
            ("foreach x $l {}; puts $x", &[]),
            ("foreach x {} {}; set x 2; puts $x", &[]),
        ] {
            let source = in_proc(body);
            assert_eq!(
                w210_lines(&source, dialect),
                expected,
                "{dialect}: {source}"
            );
        }
    }
}

/// A list a builder returns is a container W230 counts: `lrange`, `lreverse`,
/// `lrepeat`, `concat` and `join` each answer on their value route, as each
/// release computes them, and a procedure that shadows the builder is not
/// read as it.
#[test]
fn diag_counts_the_list_a_builder_returns() {
    let reads = "lindex $l 9\nputs [lindex $l 9]\n";
    // (builder, first series that has it)
    let builders = [
        ("lrange {a b c d e} 0 2", "8.4"),
        ("lreverse {c b a}", "8.5"),
        ("lrepeat 3 a", "8.5"),
        ("concat a { b c }", "8.4"),
        ("join {{a b} c}", "8.4"),
    ];
    // (program, first series, past the end where `010` is octal): `010` is 8
    // up to 8.6 and 10 from 9.0, so the `lrange` read is past the end, and
    // W230 reports it, from 9.0 only, and the `lrepeat` read before 9.0 only.
    let release = [
        (
            "set l [lrange {a b c d e f g h i j k l} 010 end]\nputs [lindex $l 3]\n",
            "8.4",
            false,
        ),
        ("set l [lrepeat 010 a]\nputs [lindex $l 9]\n", "8.5", true),
    ];
    let shadowed = "namespace eval shadow {\n    proc lrange {args} { return {a b c d e f g h i j} }\n    proc run {} {\n        set l [lrange {a b c d e} 0 2]\n        puts [lindex $l 9]\n    }\n}\nshadow::run\n";
    let bounds = |program: &str, dialect: &str| {
        diagnostics_at(program, dialect, &[])
            .into_iter()
            .filter(|(_, _, code)| code == "W230")
            .map(|(line, _, _)| line)
            .collect::<Vec<_>>()
    };
    for (series, tclsh) in tclshs_from("8.4") {
        let dialect = format!("tcl{series}");
        for (builder, first) in builders {
            if series < first {
                continue;
            }
            let program = format!("set l [{builder}]\n{reads}");
            assert_eq!(
                run_tclsh(&tclsh, &program),
                Some((true, "\n".to_owned())),
                "{series}: {program}"
            );
            assert_eq!(bounds(&program, &dialect), [2, 3], "{dialect}: {program}");
        }
        for (program, first, past_when_octal) in release {
            if series < first {
                continue;
            }
            let past = (series < "9.0") == past_when_octal;
            let printed = run_tclsh(&tclsh, program).expect("tclsh runs");
            assert!(printed.0, "{series}: {program}");
            assert_eq!(printed.1 == "\n", past, "{series}: {program}");
            assert_eq!(
                bounds(program, &dialect),
                if past { vec![2] } else { vec![] },
                "{dialect}: {program}"
            );
        }
        assert_eq!(run_tclsh(&tclsh, shadowed), Some((true, "j\n".to_owned())));
        assert!(bounds(shadowed, &dialect).is_empty(), "{dialect}");
    }
}

/// `lrepeat` with a count of 0 raises on 8.5 and is the empty list from 8.6,
/// so its route answers only under a release that decides it.
#[test]
fn diag_reads_an_empty_lrepeat_only_where_the_release_returns_it() {
    let program = "set l [lrepeat 0 a]\nputs <[lindex $l 0]>\n";
    for (series, tclsh) in tclshs_from("8.5") {
        let returns = series >= "8.6";
        let ran = run_tclsh(&tclsh, program).expect("tclsh runs");
        assert_eq!(ran.0, returns, "{series}: {ran:?}");
        let dialect = format!("tcl{series}");
        let reported = diagnostics_at(program, &dialect, &[])
            .into_iter()
            .any(|(line, _, code)| code == "W230" && line == 2);
        assert_eq!(reported, returns, "{dialect}");
    }
}

/// A literal element no write made is read before it is set although
/// another element of its array is set; an element a whole-array, computed,
/// linked or creating write may have made is not (#2374).
#[test]
fn diag_reads_an_element_no_write_made() {
    let w210_lines = |source: &str, dialect: &str| -> Vec<u64> {
        diagnostics_at(source, dialect, &[])
            .into_iter()
            .filter_map(|(line, _, code)| (code == "W210").then_some(line))
            .collect()
    };
    let in_proc = |body: &str| format!("proc p {{}} {{\n    set a(k) 1\n    {body}\n}}\np\n");
    for dialect in ["tcl8.6", "tcl9.0"] {
        for (body, expected) in [
            ("if {[info exists a(k)]} { puts $a(j) }", &[3][..]),
            ("puts $a(j)", &[3]),
            ("puts $a(k)", &[]),
            ("array set a {j 1}; puts $a(j)", &[]),
            ("set n j; set a($n) 1; puts $a(j)", &[]),
            ("foo; puts $a(j)", &[]),
            ("if {[info exists a(j)]} { puts $a(j) }", &[]),
            ("lappend a(j) x; puts $a(j)", &[]),
            ("foreach a(j) {1} {}; puts $a(j)", &[]),
            ("puts \"[eval {set a(j) 1}] $a(j)\"", &[]),
            ("puts [list [uplevel 0 {set a(j) 1}] $a(j)]", &[]),
        ] {
            let source = in_proc(body);
            assert_eq!(
                w210_lines(&source, dialect),
                expected,
                "{dialect}: {source}"
            );
        }
        assert_eq!(
            w210_lines("set a(k) 1\nputs $a(j)\n", dialect),
            [2],
            "{dialect}: top level"
        );
        let linked = "proc p {} {\n    upvar 1 arr a\n    set a(k) 1\n    puts $a(j)\n}\n\
                      set arr(j) 1\np\n";
        assert_eq!(
            w210_lines(linked, dialect),
            [0_u64; 0],
            "{dialect}: {linked}"
        );
    }
    let default = "proc p {} {\n    array default set a 0\n    set a(k) 1\n    puts $a(j)\n}\np\n";
    assert_eq!(w210_lines(default, "tcl9.0"), [0_u64; 0], "{default}");
}

/// #2845 with #2879: an existence query under a computed key reads the array
/// as a whole and is no read before set, so a later read of a literal
/// element no write made draws W210 on that read alone. Pinned tclsh
/// 8.4-9.1 run `info exists a($k)` and raise `can't read "a(j)": no such
/// element in array` at the last line.
#[test]
fn diag_reads_an_element_no_write_made_after_a_computed_key_query() {
    let w210_lines = |source: &str, dialect: &str| -> Vec<u64> {
        diagnostics_at(source, dialect, &[])
            .into_iter()
            .filter_map(|(line, _, code)| (code == "W210").then_some(line))
            .collect()
    };
    for dialect in ["tcl8.6", "tcl9.0"] {
        for (query, expected) in [
            ("info exists a($k)", &[4][..]),
            ("set e [info exists a($k)]", &[4]),
            ("if {[info exists a($k)]} {}", &[4]),
        ] {
            let source =
                format!("proc p {{k}} {{\n    set a(x) 1\n    {query}\n    puts $a(j)\n}}\np x\n");
            assert_eq!(
                w210_lines(&source, dialect),
                expected,
                "{dialect}: {source}"
            );
        }
    }
}

/// The reporter's follow-up in #2576: `ldset`'s `upvar` target is a loop
/// variable over the list it is handed, so the call may write any variable of
/// `infoErrorProc`, and W210 is silent for the whole procedure — at
/// `return $msg` as at a statement read. On 8.4 to 9.1 both calls run.
#[test]
fn diag_reads_no_return_after_a_computed_upvar_target() {
    let source = "proc ldset {varList to default} {\n    foreach var $varList {\n        \
                  upvar $var variable\n        set variable $default\n    }\n}\n\
                  proc infoErrorProc {body} {\n    ldset {opts msg} -to {}\n    \
                  foreach line [split $body \"\\n\"] {\n        \
                  lappend opts [string trim $line]\n    }\n    if {[llength $opts]} {\n        \
                  append msg \"some text\"\n    }\n    return $msg\n}\n\
                  puts [infoErrorProc \"a\\nb\"]\nputs [infoErrorProc {}]\n";
    let control = "proc p {c} {\n    if {$c} {\n        set msg x\n    }\n    return $msg\n}\n";
    for dialect in ["tcl8.6", "tcl9.0"] {
        let w210 = |source: &str| {
            diagnostics_at(source, dialect, &[])
                .into_iter()
                .filter(|(_, _, code)| code == "W210")
                .map(|(line, column, _)| (line, column))
                .collect::<Vec<_>>()
        };
        assert_eq!(w210(source), [], "{dialect}");
        assert_eq!(w210(control), [(5, 12)], "{dialect}");
    }
}

/// C214: a helper whose caller-frame script spells the one name it writes —
/// `uplevel 1 [list set from 1]`, `uplevel 1 {set from 1}` — may set `from`
/// in its caller and nothing else, so a read of a name neither it nor the
/// caller sets is still read before it is set, as it is with no call. A
/// helper whose caller-frame script is computed (`uplevel 1 $body`), or names
/// a command that is not the registry's (`uplevel 1 [list mystery x]`, a
/// procedure of the module that sets its own caller's `x`), may set any name,
/// and a read after it draws none. On 8.4 to 9.1, `a`, `b` and `c` raise
/// `can't read "nodata"`, and `d`, `e` and `f` print 1, 1 and 2.
#[test]
fn diag_reads_after_a_caller_frame_write_only_the_names_it_spells() {
    let source = "proc F {} {uplevel 1 [list set from 1]}\n\
                  proc G {} {uplevel 1 {set from 1}}\n\
                  proc H {body} {uplevel 1 $body}\n\
                  proc M {} {uplevel 1 [list mystery x]}\n\
                  proc mystery {n} {uplevel 1 [list set $n 2]}\n\
                  proc a {} {F; puts $nodata}\n\
                  proc b {} {puts $nodata}\n\
                  proc c {} {G; puts $nodata}\n\
                  proc d {} {F; G; puts $from}\n\
                  proc e {} {H {set x 1}; puts $x}\n\
                  proc f {} {M; puts $x}\n\
                  foreach p {a b c d e f} {puts \"$p [catch $p]\"}\n";
    for (series, tclsh) in tclshs_from("8.4") {
        assert_eq!(
            run_tclsh(&tclsh, source),
            Some((true, "a 1\nb 1\nc 1\n1\nd 0\n1\ne 0\n2\nf 0\n".to_owned())),
            "{series}"
        );
    }
    for dialect in ["tcl8.6", "tcl9.0"] {
        let w210: Vec<(u64, u64)> = diagnostics_at(source, dialect, &[])
            .into_iter()
            .filter(|(_, _, code)| code == "W210")
            .map(|(line, column, _)| (line, column))
            .collect();
        assert_eq!(w210, [(6, 20), (7, 17), (8, 20)], "{dialect}");
    }
}

/// A caller-frame script that runs more than registry commands writes more
/// than it spells (C214 review). `uplevel 1 {::helper; set from 1}` runs a
/// procedure whose `upvar 1` sets `hidden`; `uplevel 1 [list ::source F]`
/// runs a file that sets it; `uplevel 1 [list ::helper]` runs the procedure
/// again. Each must leave every name possibly set, a computed-head procedure
/// elsewhere in the module included, so a read of `hidden` after the call
/// draws no W210. On 8.4 to 9.1 each call prints the value `hidden` gets.
#[test]
fn diag_reads_after_a_caller_frame_script_that_runs_more_than_it_spells() {
    let file = std::env::temp_dir().join(format!("c214-sourced-{}.tcl", std::process::id()));
    std::fs::write(&file, "set hidden 2\n").expect("write sourced file");
    let path = file.to_string_lossy().into_owned();
    assert!(
        !path.contains([' ', '{', '}', '[', ']', '$', '\\', '"']),
        "{path}"
    );
    let source = format!(
        "proc ::helper {{}} {{upvar 1 hidden h; set h 1}}\n\
         proc unrelated {{cmd}} {{$cmd}}\n\
         proc F {{flag}} {{uplevel 1 {{::helper; set from 1}}; if {{$flag}} {{puts okay}}}}\n\
         proc G {{flag}} {{uplevel 1 [list ::source {path}]; if {{$flag}} {{puts okay}}}}\n\
         proc H {{flag}} {{uplevel 1 [list ::helper]; if {{$flag}} {{puts okay}}}}\n\
         proc a {{flag}} {{F $flag; puts $hidden}}\n\
         proc b {{flag}} {{G $flag; puts $hidden}}\n\
         proc c {{flag}} {{H $flag; puts $hidden}}\n\
         a 0\nb 0\nc 0\n"
    );
    for (series, tclsh) in tclshs_from("8.4") {
        assert_eq!(
            run_tclsh(&tclsh, &source),
            Some((true, "1\n2\n1\n".to_owned())),
            "{series}"
        );
    }
    for dialect in ["tcl8.6", "tcl9.0"] {
        let w210: Vec<(u64, u64)> = diagnostics_at(&source, dialect, &[])
            .into_iter()
            .filter(|(_, _, code)| code == "W210")
            .map(|(line, column, _)| (line, column))
            .collect();
        assert_eq!(w210, [], "{dialect}");
    }
    let _ = std::fs::remove_file(&file);
}

/// The #2290 `FromTo` shape, reduced: a helper sets its caller's `from` with
/// `uplevel 1 [list set from $from]`. The script's value word is substituted,
/// so the list it builds is not read, and the call may set any name: a read
/// of `data` after it, set on one path only, draws no W210. The same helper
/// spelling the whole script (`uplevel 1 [list set from 0]`) sets `from`
/// alone, and the read draws one. On 8.4 to 9.1 both print `x 0` with an
/// argument and raise `can't read "data"` without one.
#[test]
fn diag_reads_after_a_computed_caller_frame_script_stay_lenient() {
    let source = "proc FromTo {d} {\n    \
                  if {[llength $d]} {set from [lindex $d 0]} else {set from 0}\n    \
                  uplevel 1 [list set from $from]\n}\n\
                  proc Fixed {} {uplevel 1 [list set from 0]}\n\
                  proc computed {args} {\n    \
                  if {[llength $args]} {set data [lindex $args 0]}\n    \
                  FromTo {}\n    return [list $data $from]\n}\n\
                  proc spelled {args} {\n    \
                  if {[llength $args]} {set data [lindex $args 0]}\n    \
                  Fixed\n    return [list $data $from]\n}\n\
                  puts [computed x]\nputs [spelled x]\n\
                  puts [catch computed]\nputs [catch spelled]\n";
    for (series, tclsh) in tclshs_from("8.4") {
        assert_eq!(
            run_tclsh(&tclsh, source),
            Some((true, "x 0\nx 0\n1\n1\n".to_owned())),
            "{series}"
        );
    }
    for dialect in ["tcl8.6", "tcl9.0"] {
        let w210: Vec<(u64, u64)> = diagnostics_at(source, dialect, &[])
            .into_iter()
            .filter(|(_, _, code)| code == "W210")
            .map(|(line, column, _)| (line, column))
            .collect();
        assert_eq!(w210, [(14, 18)], "{dialect}");
    }
}

/// A loop or `if` merge whose entry operand is a top-level name nothing has
/// set, reached only after code the module cannot see (#2335): the code may
/// have set the name, so a read of the merge draws no W210, as a read of the
/// name straight after the code draws none. On 8.4 to 9.1, with `foo` a
/// `proc foo {} { set ::g 7 }` the file does not hold, the loop prints 7 then
/// 1 and the `if` prints 7; without that `foo`, each control below raises
/// `can't read "g"` where it is reported.
#[test]
fn diag_reads_a_merge_after_code_the_module_cannot_see() {
    let body = "while {1} {\n    puts $g\n    if {$g == 1} break\n    set g 1\n}\n";
    let w210 = |source: &str, dialect: &str| {
        diagnostics_at(source, dialect, &[])
            .into_iter()
            .filter(|(_, _, code)| code == "W210")
            .map(|(line, column, _)| (line, column))
            .collect::<Vec<_>>()
    };
    for dialect in ["tcl8.6", "tcl9.0"] {
        for source in [
            format!("foo\n{body}"),
            "foo\nforeach i {1 2} {\n    puts $g\n    set g $i\n}\n".to_owned(),
            "foo\nif {[llength $argv]} { set g 1 }\nputs $g\n".to_owned(),
        ] {
            assert_eq!(w210(&source, dialect), [], "{dialect}: {source}");
        }
        for (source, line) in [
            (body.to_owned(), 2),
            (
                "while {1} {\n    puts $g\n    foo\n    if {$g == 1} break\n    set g 1\n}\n"
                    .to_owned(),
                2,
            ),
            (format!("foo\nunset -nocomplain g\n{body}"), 4),
            (format!("if {{[llength $argv]}} foo\n{body}"), 3),
            (
                "foo\nif {[llength $argv]} { unset g }\nputs $g\n".to_owned(),
                3,
            ),
        ] {
            assert_eq!(
                w210(&source, dialect).first().map(|&(at, _)| at),
                Some(line),
                "{dialect}: {source}"
            );
        }
    }
}

/// A `for` proven true at entry runs at least once, whatever its test
/// after the step decides: a body that moves the counter past its bound
/// runs once (no W240, no W242), and only the loop false at entry is W240.
#[test]
fn diag_reads_the_entry_test_of_a_rotated_for() {
    let source = r"for {set i 0} {$i < 3} {incr i} {set i 5}
puts $i
for {set j 3} {$j < 3} {incr j} {error unexpected}
puts $j
for {set a 0} {$a < 3} {incr a} {set a 100}
for {set b 0} {$b < 3} {incr b} {incr b 50}
for {set c 0} {$c < 3} {incr c} {set d [incr c 5]}
for {set e 0} {$e < 3} {incr e} {foreach e {100} {}}
proc q {} { uplevel 1 {set f 100} }
for {set f 0} {$f < 3} {incr f} {q}
puts [list $a $b $c $d $e $f]
proc maybe_break {stop} {
    for {set count 0} {$count < 3} {incr count} {
        if {$stop} break
        set count 5
    }
    return $count
}
proc maybe_continue {skip} {
    for {set count 0} {$count < 3} {incr count} {
        set count 5
        if {$skip} continue
    }
    return $count
}
puts [list [maybe_break 0] [maybe_break 1] [maybe_continue 0] [maybe_continue 1]]
";
    for (series, tclsh) in tclshs_from("8.4") {
        assert_eq!(
            run_tclsh(&tclsh, source),
            Some((true, "6\n3\n101 51 6 5 101 101\n6 0 6 6\n".to_owned())),
            "tclsh{series}"
        );
    }
    for series in RELEASES {
        let found = diagnostics_at(source, &format!("tcl{series}"), &["W242"]);
        let loops: Vec<_> = found
            .iter()
            .filter(|(_, _, code)| matches!(code.as_str(), "W240" | "W241" | "W242"))
            .map(|(line, column, code)| (*line, *column, code.as_str()))
            .collect();
        assert_eq!(loops, [(3, 15, "W240")], "tcl{series}: {found:?}");
    }
}

/// A loop bound `$n` or step `$s` that nothing in the loop writes is read
/// as the integer the unit proves it holds where the loop starts, as a
/// literal is: each counter here moves away from its bound, so the loop
/// never ends. A guard stops each pass after 1000 under tclsh.
#[test]
fn diag_reads_a_proven_loop_bound_and_step() {
    let source = r"proc p {} { set i 0; while {$i < 10} {incr i -1} }
proc q {} { set i 0; set n 10; while {$i < $n} {incr i -1} }
proc r {} { set i 0; set s -1; while {$i < 10} {incr i $s} }
proc t {} { set n 10; set s -1; for {set i 0} {$n > $i} {incr i $s} {} }
proc u {n} { set i 0; while {$i < $n} {incr i -1} }
";
    for series in RELEASES {
        let found = diagnostics_at(source, &format!("tcl{series}"), &["W242"]);
        let loops: Vec<_> = found
            .iter()
            .filter(|(_, _, code)| matches!(code.as_str(), "W240" | "W241" | "W242"))
            .map(|(line, _, code)| (*line, code.as_str()))
            .collect();
        assert_eq!(
            loops,
            [(1, "W241"), (2, "W241"), (3, "W241"), (4, "W241")],
            "tcl{series}: {found:?}"
        );
    }
    let guarded = r"proc q {} { set i 0; set n 10; while {$i < $n} {incr i -1; if {$i < -1000} {return away}} }
proc r {} { set i 0; set s -1; while {$i < 10} {incr i $s; if {$i < -1000} {return away}} }
puts [list [q] [r]]
";
    for (series, tclsh) in tclshs_from("8.4") {
        assert_eq!(
            run_tclsh(&tclsh, guarded),
            Some((true, "away away\n".to_owned())),
            "tclsh{series}"
        );
    }
}

/// `tcl diag` over several inputs reads them as one program, so a parameter
/// takes the value every call in them passes, but only in a procedure code in
/// them can enter. A library whose procedures only each other, or nothing, in
/// it call is entered from the script that loads it (#2522): the recursion
/// `up`/`relay`, the cycle `a`/`b`/`c` and an `a` called only by a `b` nothing
/// calls fold no condition beside a file that never calls in, though every
/// call they hold passes `0`. A loader that passes `1` takes each condition
/// under tclsh 8.4 to 9.1. Beside a file that calls `b`, `a` is entered, and
/// its condition folds (I230).
#[test]
fn diag_seeds_no_procedure_only_its_own_library_calls() {
    let libraries = [
        (
            "proc up {n} {if {$n} {return nonzero}; relay 0}\nproc relay {n} {up 0}\n",
            "puts [up 1]\n",
            "nonzero\n",
        ),
        (
            "proc a {n} {b 0}\nproc b {n} {c 0}\nproc c {n} {if {$n} {return c-nonzero}; a 0}\n",
            "puts [c 1]\n",
            "c-nonzero\n",
        ),
        (
            "proc a {x} {if {$x} {return yes}; return no}\nproc b {} {a 0}\n",
            "puts [a 1]\n",
            "yes\n",
        ),
    ];
    let diag_beside = |name: &str, library: &str, other: &str| {
        let workspace = scratch_workspace(name, None);
        std::fs::write(workspace.join("lib.tcl"), library).expect("the library");
        std::fs::write(workspace.join("other.tcl"), other).expect("the other input");
        let output = tcl()
            .current_dir(&workspace)
            .args(["diag", "lib.tcl", "other.tcl"])
            .reused_output()
            .expect("failed to spawn tcl binary");
        String::from_utf8(output.stdout).expect("utf-8 stdout")
    };
    let folded: Vec<String> = libraries
        .iter()
        .enumerate()
        .map(|(index, (library, ..))| {
            (
                library,
                diag_beside(&format!("library-{index}"), library, "puts other\n"),
            )
        })
        .filter(|(_, report)| report.contains("I230"))
        .map(|(library, report)| format!("{library}{report}"))
        .collect();
    assert!(folded.is_empty(), "{}", folded.join("\n"));
    for (library, loader, printed) in libraries {
        for (series, tclsh) in tclshs_from("8.4") {
            assert_eq!(
                run_tclsh(&tclsh, &format!("{library}{loader}")),
                Some((true, printed.to_owned())),
                "tclsh{series}: {library}{loader}"
            );
        }
    }
    let entered = diag_beside("library-entered", libraries[2].0, "puts [b]\n");
    assert!(entered.contains("I230"), "{entered}");
}

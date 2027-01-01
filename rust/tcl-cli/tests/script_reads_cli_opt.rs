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

//! `tcl opt` keeps every store a script run by a word may read, and every
//! store whose command raises: each program prints the same, under each
//! release's tclsh, before and after the rewrite.

mod common;

use common::{run_tcl, run_tclsh_file, tclshs_from};
use std::fmt::Write as _;
use std::path::Path;

/// Run `programs` under each release from `from`, as written and optimised.
/// Each one stands in a file of its own, or none could show a store lost.
fn behave_alike(from: &str, programs: &[String]) {
    std::thread::scope(|scope| {
        for (series, tclsh) in tclshs_from(from) {
            scope.spawn(move || behave_alike_under(series, Path::new(&tclsh), programs));
        }
    });
}

fn behave_alike_under(series: &str, tclsh: &Path, programs: &[String]) {
    let mut lost = String::new();
    for source in programs {
        let optimised = run_tcl(&[
            "opt",
            "--source",
            source,
            "--dialect",
            &format!("tcl{series}"),
        ]);
        let before = run_tclsh_file(tclsh, source).expect("run original");
        let after = run_tclsh_file(tclsh, &optimised).expect("run rewrite");
        if after != before {
            let _ = writeln!(lost, "{source}\n=>\n{optimised}\n{before:?}\n{after:?}\n");
        }
    }
    assert!(lost.is_empty(), "tclsh{series}:\n{lost}");
}

/// `body` after a store it reads, alone and before a second store.
fn read_and_overwritten(body: &str) -> [String; 2] {
    [
        format!("proc p {{}} {{set x 3; {body}}}\nputs [p]\n"),
        format!("proc p {{}} {{set x 3; {body}; set x 5; puts $x}}\nputs [p]\n"),
    ]
}

fn reads(bodies: &[&str]) -> Vec<String> {
    bodies
        .iter()
        .flat_map(|body| read_and_overwritten(body))
        .collect()
}

/// #3132, #3159: a quoted script spells its reads through backslashes.
#[test]
fn a_quoted_script_reads_through_its_escapes() {
    behave_alike(
        "8.4",
        &reads(&[
            r#"if 1 "puts \$x""#,
            r#"if 1 "puts \[set x\]""#,
            r#"if 1 "puts \u0024x""#,
            r#"if 1 "puts \x24x""#,
            r#"if 1 "puts \044x""#,
            r#"catch "puts \[incr x\]""#,
            r#"foreach q 1 "puts \$x""#,
            r#"uplevel 0 "puts \u0024x""#,
            r#"set {a b} 7; if 1 "puts \${a b}""#,
        ]),
    );
}

/// #3159: an element is read through its array.
#[test]
fn a_quoted_script_reads_an_element() {
    let programs: Vec<String> = [
        r#"if 1 "puts \$a(x)""#,
        r#"if 1 "puts \[array get a\]""#,
        "puts [eval {set a(x)}]",
        "apply {{} {upvar 1 a v; puts $v(x)}}",
    ]
    .iter()
    .map(|body| format!("proc p {{}} {{set a(x) 1; {body}; set a(x) 5; puts $a(x)}}\nputs [p]\n"))
    .chain([r#"proc p {} {set a(x) 1; if 1 "puts \$a(x)"}
p
"#
    .to_owned()])
    .collect();
    behave_alike("8.5", &programs);
}

/// #3162: a script a substitution runs names what it reads.
#[test]
fn a_substituted_script_reads_by_name() {
    behave_alike(
        "8.4",
        &reads(&[
            "return [eval {set x}]",
            "return [eval \"set x\"]",
            "puts [eval set x]",
            "set r [eval {puts $x}]",
            "set r [catch {puts $x}]",
            "set r [if 1 {puts $x}]",
            "puts [subst {[set x]}]",
            "puts [eval {unset x}]",
            "puts [uplevel 0 {set x}]",
            "if {[eval {set x}] == 3} {puts y}",
            "switch 1 [list 1 {puts [set x]}]",
        ]),
    );
}

/// #3131: a lambda reaches its caller's variables.
#[test]
fn a_lambda_reads_its_callers_store() {
    behave_alike(
        "8.5",
        &reads(&[
            "apply {{} {upvar 1 x v; puts $v}}",
            "apply {{} {upvar x v; puts $v}}",
            "apply {{} {puts [uplevel 1 {set x}]}}",
            "apply {n {upvar 1 $n v; puts $v}} x",
            "return [apply {{} {upvar 1 x v; set v}}]",
            "apply {{} {apply {{} {upvar 2 x v; puts $v}}}}",
        ]),
    );
}

/// #3161: the script of a `switch` arm or a `foreach` is its word's value.
#[test]
fn a_quoted_arm_is_substituted_before_it_runs() {
    behave_alike(
        "8.4",
        &reads(&[
            r#"switch 1 1 "puts \$x""#,
            r#"switch 1 {1 "puts \$x"}"#,
            r#"switch 1 {1 - 2 "puts \$x"}"#,
            r"switch 1 {1 puts\ \$x}",
            r#"switch 1 1 "puts \"a\tb\$x\"""#,
            r#"switch -glob ab {a* "puts \$x"}"#,
        ]),
    );
}

/// A branch before the script decides which store it reads.
#[test]
fn a_script_reads_every_store_that_reaches_it() {
    behave_alike(
        "8.4",
        &reads(&[
            r#"if {[clock seconds] > 0} {set x 4}; if 1 "puts \$x""#,
            "if {[clock seconds] > 0} {set x 4} else {set x 6}; puts [eval {set x}]",
            "foreach q {1 2} {puts [eval {set x}]; set x $q}",
            "eval $s",
        ])
        .into_iter()
        .map(|source| source.replace("proc p {}", "proc p {{s {puts $x}}}"))
        .collect::<Vec<_>>(),
    );
}

/// #3163: a command the parser rejects raises, so its store stays.
#[test]
fn a_store_the_parser_rejects_is_kept() {
    let programs: Vec<String> = [
        "set {a b}(c) 1",
        "set {a}b 1",
        "set \"a\"b 1",
        "set z {a}b",
        "set z \"a\"b",
        "set z {a}{b}",
        "set z [list \"a\"b]",
    ]
    .iter()
    .map(|store| format!("proc p {{}} {{{store}; puts hi}}\nputs [catch {{p}} m]$m\n"))
    .collect();
    behave_alike("8.4", &programs);
}

/// #3369: a command whose name is computed may be `uplevel` or `upvar`, so a
/// caller's store may be read through it.
#[test]
fn a_computed_command_reads_its_callers_locals() {
    let look = "{puts [info exists k]}";
    let mut programs: Vec<String> = [
        format!("proc g {{}} {{set c uplevel; $c 1 {look}}}"),
        format!("proc g {{{{c uplevel}}}} {{$c 1 {look}}}"),
        "proc g {} {set c uplevel; set r [$c 1 {info exists k}]; puts $r}".to_owned(),
        "proc g {} {set c uplevel; if {[$c 1 {info exists k}]} {puts y} else {puts n}}".to_owned(),
        "proc g {} {set c upvar; $c 1 k z; puts [info exists z]}".to_owned(),
        format!("proc g {{}} {{set c up; ${{c}}level 1 {look}}}"),
        format!("proc g {{}} {{[string range auplevel 1 end] 1 {look}}}"),
        format!("proc g {{}} {{set c uplevel; uplevel 0 {{$c 1 {look}}}}}"),
        format!("proc g {{}} {{set c uplevel; eval {{$c 1 {look}}}}}"),
        format!("proc h {{}} {{set c uplevel; $c 2 {look}}}\nproc g {{}} {{h}}"),
        format!("proc h {{}} {{uplevel 1 {{$c 1 {look}}}}}\nproc g {{}} {{set c uplevel; h}}"),
        format!(
            "proc h {{n}} {{set c uplevel; if {{$n}} {{h 0; set c 0}} else {{$c 3 {look}}}}}\n\
             proc g {{}} {{h 1}}"
        ),
    ]
    .iter()
    .flat_map(|callee| {
        [
            format!("{callee}\nproc f {{n}} {{set k $n; g; return x}}\nputs [catch {{f 2}} m]$m\n"),
            format!(
                "{callee}\nproc f {{n}} {{set k $n; set r [g]; return x}}\n\
                 puts [catch {{f 2}} m]$m\n"
            ),
        ]
    })
    .collect();
    programs.push(
        "proc g {} {set c uplevel; $c 1 {set k 7}}\n\
         proc f {} {set k 1; g; return $k}\nputs [f]\n"
            .to_owned(),
    );
    behave_alike("8.4", &programs);
}

/// #3394: a method called through `my` may link or read a local of the method
/// that calls it.
#[test]
fn a_method_called_through_my_reads_its_callers_locals() {
    let programs: Vec<String> = [
        ("show {v} {upvar 1 $v z; puts $z}", "my show k"),
        ("show {} {upvar 1 k z; puts [info exists z]}", "my show"),
        ("show {} {uplevel 1 {puts [info exists k]}}", "my show"),
        (
            "show {} {set c uplevel; $c 1 {puts [info exists k]}}",
            "my show",
        ),
        ("show {} {upvar 1 k z; return $z}", "set r [my show]; puts $r"),
        ("show {v} {upvar 1 $v z; unset z}", "my show k; puts [info exists k]"),
    ]
    .iter()
    .map(|(method, call)| {
        format!(
            "oo::class create A {{\nmethod {method}\nmethod f {{n}} {{set k $n; {call}; return x}}\n}}\n\
             puts [catch {{[A new] f 2}} m]$m\n"
        )
    })
    .collect();
    behave_alike("8.6", &programs);
}

/// #3393, #3516: the iRules `call` runs a procedure that may read a local, in the same
/// event or a later one.
#[test]
fn a_procedure_run_by_call_reads_its_callers_locals() {
    for (procedure, call, kept) in [
        ("p {n} {upvar 1 $n x; log local0. $x}", "call p d", true),
        ("p {} {upvar 1 d x; log local0. $x}", "call p", true),
        (
            "p {} {set c uplevel; $c 1 {log local0. $d}}",
            "call p",
            true,
        ),
        (
            "p {n} {upvar 1 $n x; return $x}",
            "log local0. [call p d]",
            true,
        ),
        (
            "p {n} {upvar 1 $n x; log local0. $x}",
            "set p p; call $p d",
            true,
        ),
        (
            "p {n} {upvar 1 $n x; log local0. $x}",
            "set nm d; call p $nm",
            true,
        ),
        (
            "p {n} {upvar 1 $n x; log local0. $x}",
            "foreach nm {d} {call p $nm}",
            true,
        ),
        ("p {n} {log local0. $n}", "call lib::p d", true),
        ("p {n} {log local0. $n}", "call p d", false),
    ] {
        for next in ["", "}\nwhen HTTP_RESPONSE {\n"] {
            let source = format!(
                "proc {procedure}\nwhen HTTP_REQUEST {{\n    set d 0\n{next}    {call}\n}}\n"
            );
            let optimised = run_tcl(&["opt", "--source", &source, "--dialect", "f5-irules"]);
            let unused = optimised.contains("# O126: 'd' may be unused");
            assert_eq!(!unused, kept, "{source}\n{optimised}");
            assert!(optimised.contains("set d 0"), "{source}\n{optimised}");
        }
    }
}

/// #3457: the iRules `call` runs a procedure that may write a local, so an
/// earlier value is not forwarded past it.
#[test]
fn a_procedure_run_by_call_writes_its_callers_locals() {
    for (procedure, call) in [
        ("p {n} {upvar 1 $n v; set v 7}", "call p d"),
        ("p {n} {upvar 1 $n v; incr v}", "call p d"),
        ("p {} {upvar 1 d v; set v 7}", "call p"),
        ("p {} {uplevel 1 {set d 7}}", "call p"),
        ("p {n} {upvar 1 $n v; set v 7}", "set r [call p d]"),
        ("p {n} {upvar 1 $n v; set v 7}", "set q p; call $q d"),
    ] {
        for (read, folded) in [
            ("log local0. \"write $d\"", "write 1"),
            (
                "if {$d == 1} { log local0. one } else { log local0. two }",
                "    log local0. one",
            ),
        ] {
            let source = format!(
                "proc {procedure}\nwhen HTTP_REQUEST {{\n    set d 1\n    {call}\n    {read}\n}}\n"
            );
            for profile in ["standard", "full"] {
                let optimised = run_tcl(&[
                    "opt",
                    "--source",
                    &source,
                    "--dialect",
                    "f5-irules",
                    "--profile",
                    profile,
                ]);
                assert!(!optimised.contains(folded), "{source}\n{optimised}");
                assert!(optimised.contains(read), "{source}\n{optimised}");
            }
        }
    }
}

/// #3478: `helpers` declare `h`, whose script in a `[…]` reads its caller's
/// local, or that of a procedure further out.
#[test]
fn a_substituted_script_reads_its_callers_locals() {
    let programs: Vec<_> = [
        "proc h {} {return [uplevel 1 {set k}]}",
        "proc h {} {return [uplevel 1 set k]}",
        "proc h {} {return [uplevel 1 [list set k]]}",
        "proc h {} {set b {set k}; return [uplevel 1 $b]}",
        "proc h {} {return [expr {[uplevel 1 {set k}] + 1}]}",
        "proc h {} {return [catch {uplevel 1 {set k}} v]$v}",
        "interp alias {} up {} uplevel 1\nproc h {} {return [up {set k}]}",
        "proc i {} {return [uplevel 1 {return [uplevel 1 {set k}]}]}\nproc h {} {i}",
        "proc i {} {uplevel 1 {upvar 1 k v; set v}}\nproc h {} {i}",
        "proc i {} {uplevel 2 {uplevel 1 {set k}}}\nproc j {} {i}\nproc h {} {j}",
        "proc i {} {uplevel 2 {set k}}\nproc j {} {uplevel 1 {i}}\nproc h {} {j}",
    ]
    .iter()
    .map(|helpers| format!("{helpers}\nproc g {{}} {{set k 7; puts [h]}}\ng\n"))
    .collect();
    behave_alike("8.4", &programs);
    for source in &programs {
        let report = run_tcl(&["diag", "--source", source, "--dialect", "tcl8.6"]);
        assert!(!report.contains("Variable 'k'"), "{source}\n{report}");
    }
}

/// A script that only writes a variable, or runs in another frame, reads no
/// store here.
#[test]
fn a_store_no_script_reads_is_still_removed() {
    for body in [
        "set r [eval {set x 5}]; puts $r",
        "catch {set x 5}",
        "set r [catch {lindex $y 0}]; puts $r",
        "apply {{} {set x 1}}",
        "puts [string length {a x b}]",
        "set r [catch {puts a}]; puts $r",
    ] {
        let source = format!("proc p {{}} {{set x 3; {body}}}\np\n");
        let optimised = run_tcl(&["opt", "--source", &source, "--dialect", "tcl8.6"]);
        assert!(!optimised.contains("set x 3"), "{source}\n{optimised}");
    }
    let source = "proc h {} {return [uplevel #0 {set k}]}\nset k 1\nproc p {} {set x 3; h}\np\n";
    let optimised = run_tcl(&["opt", "--source", source, "--dialect", "tcl8.6"]);
    assert!(!optimised.contains("set x 3"), "{source}\n{optimised}");
}

/// #3514: a package's command may use `upvar` on a name it is given, so the
/// store before the call stays and no value crosses the call.
#[test]
fn a_store_a_package_command_is_given_by_name_is_kept_3514() {
    for (store, body) in [
        ("set argv {-v f}", "cmdline::getopt argv {v} o; puts $argv"),
        (
            "set argv {-v f}",
            "while {[cmdline::getopt argv {v} o] > 0} {}; puts $argv",
        ),
        (
            "set argv {-v f}",
            "set r [cmdline::getopt argv {v} o]; puts $argv$r",
        ),
        (
            "set argv {-v f}",
            "catch {cmdline::getopt argv {v} o}; puts $argv",
        ),
        ("set argv {-v f}", "return [cmdline::getopt argv {v} o]"),
        ("set a(k) 1", "cmdline::getopt a(k) {v} o; puts $a(k)"),
        ("set d 101", "asn::asnGetBitString d b; puts $d"),
        ("set a {-v f}", "cmdline::getKnownOpt a {v} o p; puts $a"),
    ] {
        let source = format!("proc p {{}} {{{store}; {body}}}\np\n");
        // Tcllib 2.0 is for 8.5 and later, and older ones run on 8.4.
        for dialect in ["tcl8.4", "tcl8.6"] {
            let optimised = run_tcl(&["opt", "--source", &source, "--dialect", dialect]);
            assert!(
                optimised.contains(store),
                "{dialect}\n{source}\n{optimised}"
            );
            assert!(!optimised.contains("puts 101"), "{source}\n{optimised}");
            assert!(!optimised.contains("puts {-v f}"), "{source}\n{optimised}");
        }
    }
    // A name the call is not given, and a value, are as they were.
    for body in ["cmdline::getopt argv {v} o", "textutil::trim::trim $x"] {
        let source = format!("proc p {{}} {{set x 3; {body}}}\np\n");
        let optimised = run_tcl(&["opt", "--source", &source, "--dialect", "tcl8.6"]);
        assert!(!optimised.contains("set x 3"), "{source}\n{optimised}");
    }
}

/// #3675: a computed word may be the name of any variable that the file also
/// spells as data, and of no other.
#[test]
fn a_store_a_package_command_may_be_given_in_a_variable_is_kept_3675() {
    for (names, call) in [
        (
            "set which total",
            "htmlparse::parse -cmd list -incvar $which $s",
        ),
        (
            "set which total",
            "htmlparse::parse -cmd list -incvar [set which] $s",
        ),
        (
            "set l {n total}",
            "htmlparse::parse -cmd list -incvar [lindex $l 1] $s",
        ),
    ] {
        let source = format!(
            "set total 4\n{names}\n{call}\nputs $total\n\
             proc p {{s}} {{set other 7; {names}; set total 5; {call}; puts $total; return $other}}\n"
        );
        let optimised = run_tcl(&["opt", "--source", &source, "--dialect", "tcl8.6"]);
        for kept in ["set total 4", " 5", "return 7"] {
            assert!(optimised.contains(kept), "{source}\n{optimised}");
        }
        assert_eq!(
            optimised.matches("puts $total").count(),
            2,
            "{source}\n{optimised}"
        );
    }
}

/// A command reads the variable whose name only a literal expansion spells, and
/// its error depends on the value.
#[test]
fn a_name_that_only_an_expansion_spells_is_read() {
    for call in ["incr {*}{n 3}", "lset {*}{n 7 4}", "dict set {*}{n 3 4}"] {
        let source =
            format!("proc p {{}} {{set n abc; {call}; set n 9; return $n}}\nputs [catch p m]$m\n");
        let optimised = run_tcl(&["opt", "--source", &source, "--dialect", "tcl8.6"]);
        assert!(optimised.contains("set n abc"), "{source}\n{optimised}");
    }
    for word in [
        "[list [incr {*}{n 3}]]",
        "a[list [append {*}{n 3}]]",
        "[return [incr {*}{n 3}]]",
    ] {
        let source =
            format!("proc p {{}} {{set n 41; puts {word}; set n 9; return $n}}\nputs [p]\n");
        let optimised = run_tcl(&["opt", "--source", &source, "--dialect", "tcl8.6"]);
        assert!(optimised.contains("set n 41"), "{source}\n{optimised}");
    }
    let source = "proc p {} {set n abc; puts {*}{n}; set n 9; return $n}\n";
    let optimised = run_tcl(&["opt", "--source", source, "--dialect", "tcl8.6"]);
    assert!(!optimised.contains("set n abc"), "{source}\n{optimised}");
}

/// A coroutine runs its command in the global frame, and a script among that
/// command's words with it.
#[test]
fn a_script_that_a_nested_coroutine_runs_reads_globals() {
    for command in [
        "eval {puts $n}",
        "if 1 {puts $n}",
        "catch {puts $n}",
        "subst {$n}",
    ] {
        let source = format!("set n abc\nset r [coroutine c {command}]\nset n 41\nputs $n$r\n");
        let optimised = run_tcl(&["opt", "--source", &source, "--dialect", "tcl8.6"]);
        assert!(optimised.contains("set n abc"), "{source}\n{optimised}");
    }
}

/// Tcl 8.4 raises an error for a variable that holds `Inf` or `NaN` as a
/// condition, and none for the same word written there. `1e400` is the reverse.
#[test]
fn a_double_out_of_range_stays_in_its_variable_on_tcl_84() {
    for value in ["Inf", "-Inf", "NaN", "1e400"] {
        for condition in ["$b", "($b)", "!($b)"] {
            let source = format!(
                "proc p {{}} {{set b {value}; if {{{condition}}} {{return yes}}; return no}}\n"
            );
            let optimised = run_tcl(&["opt", "--source", &source, "--dialect", "tcl8.4"]);
            assert!(optimised.contains("$b"), "{source}\n{optimised}");
        }
    }
    for (value, condition) in [
        ("Inf", "+($b)"),
        ("Inf", "!!$b"),
        ("NaN", "!!$b"),
        ("NaN", "+($b)"),
        ("NaN", "$b + 0"),
        ("1e400", "!!$b"),
        ("Inf", "$b + 0"),
        ("1e400", "+($b)"),
        ("1e400", "$b + 0"),
        ("1e-400", "$b + 0"),
    ] {
        let source = format!(
            "proc p {{}} {{set b {value}; if {{{condition}}} {{return yes}}; return no}}\n"
        );
        let optimised = run_tcl(&["opt", "--source", &source, "--dialect", "tcl8.4"]);
        assert!(!optimised.contains("if {$b}"), "{source}\n{optimised}");
    }
    let source = "proc p x {if {!!$x} {return yes}; return no}\n";
    for dialect in ["tcl8.4", "tcl8.6"] {
        let optimised = run_tcl(&["opt", "--source", source, "--dialect", dialect]);
        assert!(optimised.contains("if {$x}"), "{dialect}\n{optimised}");
    }
    let source = "proc p {} {set b Inf; if {!!$b} {return yes}; return no}\n";
    let optimised = run_tcl(&["opt", "--source", source, "--dialect", "tcl8.6"]);
    assert!(!optimised.contains("!!"), "{source}\n{optimised}");
    let source = "proc p {} {set b 1.5; if {$b > [clock seconds]} {return yes}; return no}\n";
    let optimised = run_tcl(&["opt", "--source", source, "--dialect", "tcl8.4"]);
    assert!(optimised.contains("1.5 >"), "{source}\n{optimised}");
}

/// #3751: Tcl 8.4 reads an integer past 64 bits, or `08`, otherwise from a
/// variable than from the text, and a parameter may hold its default.
#[test]
fn a_number_tcl_84_cannot_read_stays_in_its_variable_3751() {
    let big = "99999999999999999999";
    for (program, kept) in [
        (
            format!("proc p {{}} {{set b {big}; return [expr {{$b * 1}}]}}\n"),
            "$b * 1",
        ),
        (
            format!("proc p {{}} {{set b {big}; if {{$b == $b}} {{return yes}}; return no}}\n"),
            "{$b == $b}",
        ),
        (
            "proc p {{b Inf}} {if {!!$b} {return yes}; return no}\n".to_owned(),
            "{!!$b}",
        ),
        (
            "proc p {} {set b 08; for {set i 0} {$i < 1 && (!!$b)} {incr i} {return in}}\n"
                .to_owned(),
            "&& !!$b}",
        ),
        (
            "proc p {} {set b 08; for {set i 0} {$i < 1 && ($b && 1)} {incr i} {return in}}\n"
                .to_owned(),
            "$b && 1",
        ),
    ] {
        let optimised = run_tcl(&["opt", "--source", &program, "--dialect", "tcl8.4"]);
        assert!(optimised.contains(kept), "{program}\n{optimised}");
        let optimised = run_tcl(&["opt", "--source", &program, "--dialect", "tcl9.0"]);
        assert!(!optimised.contains(kept), "{program}\n{optimised}");
    }
}

/// #3506: the brackets of a quoted `subst` template may be escaped.
#[test]
fn a_command_in_an_escaped_template_writes_3506() {
    let programs: Vec<String> = [
        r#"subst "\[set i 7]""#,
        r#"subst "x \[set i 7]""#,
        r#"subst "x {\[set i 7]}""#,
        r#"subst "\x5bset i 7]""#,
        r"subst \[set\ i\ 7]",
        r#"set r [subst "\[set i 7]"]"#,
        r#"puts [subst "\[set i 7]"]"#,
        r#"if {[subst "\[set i 7]"] == 7} {puts a}"#,
    ]
    .iter()
    .map(|body| format!("proc p {{}} {{set i 0; {body}; puts $i}}\np\n"))
    .collect();
    behave_alike("8.4", &programs);
}

/// #3401: a link outlasts the `catch` or `try` whose script makes it.
#[test]
fn a_store_through_a_link_a_caught_script_makes_3401() {
    let programs = |hosts: &[&str]| -> Vec<String> {
        [
            "upvar 0 n l; set l 6; eval {set z 3}",
            "upvar 0 n l; if 1 {set l 6}",
            "upvar 0 n l; foreach a {1 2} {incr l}; eval {set z 3}",
            "if 1 {upvar 0 n l}; eval {set z 3}; set l 6",
            "upvar 0 n l; eval {set z 3}",
        ]
        .iter()
        .flat_map(|script| {
            hosts.iter().map(move |host| {
                let host = host.replace("SCRIPT", script);
                format!("proc p {{}} {{set n 8; {host}; puts $n; set l 5; puts $n}}\np\n")
            })
        })
        .collect()
    };
    behave_alike("8.4", &programs(&["catch {SCRIPT} m", "catch {SCRIPT}"]));
    behave_alike(
        "8.6",
        &programs(&[
            "try {SCRIPT} finally {set q 1}",
            "try {error e} on error {} {SCRIPT}",
        ]),
    );
}

/// #3401: so does a link to a global that a top-level script makes, in `catch`
/// or in `[…]`, however it names the frame.
#[test]
fn a_store_through_a_link_to_a_global_a_script_makes_3401() {
    let mut programs = Vec::new();
    for link in ["upvar 0 g z", "upvar #0 g z", "upvar 0 ::g z"] {
        for host in [
            "catch {LINK}",
            "puts [catch {LINK}]",
            "set r [catch {LINK}]",
            "if {[catch {LINK}]} {exit}",
            "puts <[LINK]>",
        ] {
            let host = host.replace("LINK", link);
            programs.push(format!("set g 3\n{host}\nset z 5\nputs $g\n"));
            if link == "upvar 0 g z" {
                programs.push(format!(
                    "proc p {{}} {{\nset g 3\n{host}\nset z 5\nputs $g\n}}\np\n"
                ));
            }
        }
    }
    behave_alike("8.4", &programs);
    behave_alike(
        "8.5",
        &[
            "catch {namespace upvar :: g z}",
            "puts [catch {namespace upvar :: g z}]",
        ]
        .map(|host| format!("set g 3\n{host}\nset z 5\nputs $g\n")),
    );
}

/// #3400: a name that a word has to quote is one variable in every spelling,
/// and no rewrite prints it bare.
#[test]
fn a_name_that_needs_quoting_is_kept_as_written_3400() {
    let mut programs: Vec<String> = [
        r"set a\ b 5; set c 6; set d [expr {${a b}+$c}]; puts $d",
        r"set {a b} 4; puts [incr a\ b]; puts ${a b}",
        r"set {a b} 1; if {[catch {error q} a\ b]} {puts ${a b}}",
        r"set {a b} 1; append {a b} c; puts ${a b}",
        r"set a\-b 4; puts [incr a-b]; puts ${a-b}",
        r"set a\$b 4; puts [incr {a$b}]; puts [set {a$b}]",
        r"set {a(x y)} 4; puts [incr a(x\ y)]; puts $a(x y)",
        r"set a\{b [expr {1+2}]; puts [set a\{b]",
        r"foreach {{a b}} {1 2} {incr {a b}}; puts ${a b}",
    ]
    .iter()
    .map(|body| format!("proc p {{}} {{{body}}}\np\n"))
    .collect();
    programs.extend(
        [
            "set {a b} 4; puts [incr a\\ b]; puts ${a b}\n",
            "proc p {} {global {a b}; set {a b} 4; puts [incr a\\ b]}\np\nputs ${a b}\n",
            "namespace eval n {set {a b} 4; puts [incr a\\ b]; puts ${a b}}\n",
        ]
        .map(String::from),
    );
    behave_alike("8.4", &programs);
    let source = "proc p {} {set {a b} 4; puts ${a b}}\nproc q {} {set c 6; puts $c}\n";
    let optimised = run_tcl(&["opt", "--source", source, "--dialect", "tcl8.6"]);
    assert!(optimised.contains("puts 6"), "{optimised}");
}

/// #3718: a rewrite of a `set` keeps the braces of a name that needs them.
#[test]
fn a_rewritten_store_keeps_the_braces_of_its_name_3718() {
    let names = [
        "a$b", "a$i", "a($i)", "a([f])", "a[f]", "a[", "$i", "::a$b", "",
    ];
    let bodies = [
        "set @ [expr {1+2}]; puts [set @]",
        "set @ [expr {$p+0}]; puts [set @]",
        "set @ [expr {$p*8}]; puts [set @]",
        "set @ 4; set @ [expr {[set @] + 1}]; puts [set @]",
        "set @ 4; set @ [expr {${#} + 1}]; puts ${#}",
        "set @ 4; set @ [expr {${#} - 3}]; puts ${#}",
        "set n 7; set @ 4; set @ [expr {${#} + $n}]; puts ${#}",
        "while {$p < 3} {incr p; set @ [expr {$p+0}]}; puts ${#}",
        "set @ [expr {1+2}]; unset @; puts [info exists @]",
    ];
    let programs: Vec<String> = names
        .iter()
        .flat_map(|name| {
            bodies.map(|body| {
                let body = body.replace('@', &format!("{{{name}}}")).replace('#', name);
                format!("proc f {{}} {{return k}}\nproc q {{p}} {{set i 7; {body}}}\nq 1\n")
            })
        })
        .collect();
    behave_alike("8.4", &programs);
    let source = "proc p {} {set {a$b} [expr {1+2}]; puts [set {a$b}]}\np\n";
    let optimised = run_tcl(&["opt", "--source", source, "--dialect", "tcl8.6"]);
    assert!(optimised.contains("set {a$b} 3"), "{optimised}");
}

/// #3744: an option in the string of a `switch` makes a body a pattern list,
/// or the string, so no store moves into that body.
#[test]
fn a_store_stays_before_a_switch_whose_string_may_be_an_option_3744() {
    let program = |switch: &str| {
        let calls: String = ["abc", "-glob", "-regexp", "--", "-matchvar", "xyz"]
            .map(|c| format!("puts [catch {{q {{{c}}}}} m]$m\n"))
            .concat();
        format!("proc q {{c}} {{\n    set m $c$c\n    {switch}\n    return done\n}}\n{calls}")
    };
    let kept = [
        "switch $c abc {puts $m}",
        "switch \"$c\" abc {puts $m; puts b}",
        "switch -exact $c abc {puts $m}",
        "switch [string trim $c] abc {puts $m}",
        "switch -regexp $c v {puts $m} {set} {puts hit}",
        "if {[string length $c]} {switch $c abc {puts $m}}",
    ]
    .map(program);
    behave_alike("8.4", &kept);
    let moves = [
        "switch -- $c abc {puts $m}",
        "switch $c {abc {puts $m} default {puts d}}",
        "switch $c abc {puts $m} default {puts d}",
        "switch x$c xabc {puts $m}",
    ]
    .map(program);
    behave_alike("8.4", &moves);
    for source in &moves {
        let optimised = run_tcl(&["opt", "--source", source, "--dialect", "tcl8.6"]);
        assert!(optimised.contains("{set m $c$c; puts $m"), "{optimised}");
    }
}

/// Scripts that set `name` in branches on `$n`, some after a first store.
fn branch_stores(name: &str) -> [String; 4] {
    [
        format!("if {{$n}} {{set {name} 7}} else {{set {name} 8}}"),
        format!("set {name} 6; if {{$n}} {{set {name} 7}}"),
        format!("switch -- $n {{0 {{set {name} 7}} 1 {{set {name} 8}} default {{set {name} 9}}}}"),
        format!(
            "if {{$n > 1}} {{set {name} 7}} elseif {{$n}} {{set {name} 8}} else {{set {name} 9}}"
        ),
    ]
}

/// #3517: a store in a branch is read by a method, or by a computed
/// `uplevel`, after the branches meet.
#[test]
fn a_store_in_a_branch_is_read_past_the_merge_3517() {
    let method: Vec<String> = branch_stores("k")
        .iter()
        .flat_map(|setup| {
            ["my show k", "[self] show k"].map(|call| {
                format!(
                    "oo::class create A {{\n    method show {{v}} {{upvar 1 $v z; puts $z}}\n    \
                     method f {{n}} {{{setup}; {call}; return x}}\n}}\n\
                     puts [catch {{[A new] f 1}} m]$m\nputs [catch {{[A new] f 0}} m]$m\n"
                )
            })
        })
        .collect();
    behave_alike("8.6", &method);
    let computed: Vec<String> = branch_stores("k")
        .iter()
        .flat_map(|setup| {
            [
                "set c uplevel; $c 1 {puts $k}",
                "set c upvar; $c 1 k z; puts $z",
            ]
            .map(|body| {
                format!(
                    "proc g {{}} {{{body}}}\nproc f {{n}} {{{setup}; g; return x}}\n\
                     puts [catch {{f 1}} m]$m\nputs [catch {{f 0}} m]$m\n"
                )
            })
        })
        .collect();
    behave_alike("8.4", &computed);
}

/// The same with calls before and after the branches: a later call reads the
/// stores made since the first one (#2975).
#[test]
fn a_store_between_two_calls_is_read_by_the_second() {
    let programs: Vec<String> = branch_stores("k")
        .iter()
        .flat_map(|setup| {
            [
                format!("set k 1; my show k; {setup}; my show k"),
                format!("set k 1; my show k; {setup}; my none; my show k"),
                format!("{setup}; my show k; {setup}; my show k; my none"),
            ]
        })
        .map(|body| {
            format!(
                "oo::class create A {{\n    method show {{v}} {{upvar 1 $v z; puts $z}}\n    \
                 method none {{}} {{}}\n    method f {{n}} {{{body}; return x}}\n}}\n\
                 puts [catch {{[A new] f 1}} m]$m\nputs [catch {{[A new] f 0}} m]$m\n"
            )
        })
        .collect();
    behave_alike("8.6", &programs);
}

/// #3516: the name an `upvar` helper aliases reaches it through a variable.
#[test]
fn a_helper_reads_the_variable_a_variable_names_3516() {
    let mut programs = vec![
        "proc p {n} {upvar 1 $n x; puts $x}\n\
         proc f {a} {set d $a; set e $a; foreach nm {d e} {p $nm}; return x}\n\
         puts [catch {f 7} m]$m\n"
            .to_owned(),
        "proc p {args} {foreach n $args {upvar 1 $n x; puts $x}}\n\
         proc f {a} {set d $a; set e $a; foreach nm {d e} {p $nm}; return x}\n\
         puts [catch {f 7} m]$m\n"
            .to_owned(),
    ];
    programs.extend(branch_stores("d").iter().map(|setup| {
        format!(
            "proc p {{n}} {{upvar 1 $n x; puts $x}}\n\
             proc f {{n}} {{{setup}; set nm d; p $nm; return x}}\n\
             puts [catch {{f 1}} m]$m\nputs [catch {{f 0}} m]$m\n"
        )
    }));
    // The level is computed too, or the words are expanded.
    for alias in [
        "proc bump {nm {l 1}} {upvar $l $nm v; incr v}",
        "proc bump {nm} {upvar #[expr {[info level]-1}] $nm v; incr v}",
    ] {
        for call in ["bump $n", "outer $n", "bump x"] {
            programs.push(format!(
                "{alias}\nproc outer {{m}} {{set y 1; bump y; return $y}}\n\
                 proc p {{}} {{set x 9; set n x; puts [{call}]; return ok}}\nputs [p]\n"
            ));
        }
    }
    behave_alike("8.4", &programs);
    behave_alike(
        "8.5",
        &["set n x; puts [bump $n]", "puts [bump x]"].map(|body| {
            format!(
                "proc bump {{nm}} {{upvar 1 {{*}}[list $nm v]; incr v}}\n\
                 proc p {{}} {{set x 9; {body}}}\np\n"
            )
        }),
    );
}

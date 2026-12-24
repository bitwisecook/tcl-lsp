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
    for (series, tclsh) in tclshs_from(from) {
        let mut lost = String::new();
        for source in programs {
            let optimised = run_tcl(&[
                "opt",
                "--source",
                source,
                "--dialect",
                &format!("tcl{series}"),
            ]);
            let before = run_tclsh_file(Path::new(&tclsh), source).expect("run original");
            let after = run_tclsh_file(Path::new(&tclsh), &optimised).expect("run rewrite");
            if after != before {
                let _ = writeln!(lost, "{source}\n=>\n{optimised}\n{before:?}\n{after:?}\n");
            }
        }
        assert!(lost.is_empty(), "tclsh{series}:\n{lost}");
    }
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
    ] {
        let source = format!("proc p {{}} {{{store}; {body}}}\np\n");
        let optimised = run_tcl(&["opt", "--source", &source, "--dialect", "tcl8.6"]);
        assert!(optimised.contains(store), "{source}\n{optimised}");
        assert!(!optimised.contains("puts 101"), "{source}\n{optimised}");
        assert!(!optimised.contains("puts {-v f}"), "{source}\n{optimised}");
    }
    // A name the call is not given, and a value, are as they were.
    for body in [
        "cmdline::getopt argv {v} o",
        "puts [textutil::trim::trim $x]",
    ] {
        let source = format!("proc p {{}} {{set x 3; {body}}}\np\n");
        let optimised = run_tcl(&["opt", "--source", &source, "--dialect", "tcl8.6"]);
        assert!(!optimised.contains("set x 3"), "{source}\n{optimised}");
    }
}

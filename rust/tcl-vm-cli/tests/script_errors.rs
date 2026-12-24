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

//! An error that ends a script file, as `tclsh` reports it: the whole
//! `errorInfo` trace on stderr, ending with where in the file it occurred, and
//! exit status 1. The expectations are tclsh 8.4.20 through 9.1.0's, the
//! script's path written `PATH`.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

const RELEASES: [&str; 5] = ["8.4", "8.5", "8.6", "9.0", "9.1"];

/// A directory of its own for one test's scripts.
fn scratch(test: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("tclvm-script-errors-{}-{test}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("creates the scratch directory");
    dir
}

/// Run the script at `path` under `release`: its stdout, its stderr with the
/// path written `PATH`, and whether it exited 1.
fn run(path: &Path, release: &str) -> (String, String, bool) {
    let output = Command::new(env!("CARGO_BIN_EXE_tclvm"))
        .args(["--tcl-version", release])
        .arg(path)
        .env("LC_ALL", "C.UTF-8")
        .output()
        .expect("run tclvm");
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    let path = path.to_str().expect("a UTF-8 path");
    (
        text(&output.stdout),
        text(&output.stderr).replace(path, "PATH"),
        output.status.code() == Some(1),
    )
}

fn write(dir: &Path, name: &str, source: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, source).expect("writes the script");
    path
}

#[test]
fn a_body_that_fails_to_parse_keeps_its_eval_or_uplevel_frame() {
    let dir = scratch("first-parse-failure");
    let path = write(
        &dir,
        "parse.tcl",
        r#"proc show {label script} {
    catch {uplevel #0 $script}
    puts "$label: [string map [list \n { | }] $::errorInfo]"
}
show uplevel-first {set y "a"b}
show uplevel-after {set p 1; set y "a"b}
catch {eval {set y "a"b}}
puts "eval-first: [string map [list \n { | }] $::errorInfo]"
proc p {} {set y "a"b}
catch p
puts "proc-first: [string map [list \n { | }] $::errorInfo]"
"#,
    );

    for release in RELEASES {
        let (stdout, stderr, failed) = run(&path, release);
        assert!(!failed && stderr.is_empty(), "{release}: {stderr}");
        let proc_frame = if release == "8.4" {
            r#"(compiling body of proc "p", line 1) |     invoked from within | "p""#
        } else {
            r#"(procedure "p" line 1) |     invoked from within | "p""#
        };
        for (label, invocation) in [
            (
                "uplevel-first",
                r#"("uplevel" body line 1) |     invoked from within | "uplevel #0 $script""#,
            ),
            (
                "uplevel-after",
                r#"("uplevel" body line 1) |     invoked from within | "uplevel #0 $script""#,
            ),
            (
                "eval-first",
                r#"("eval" body line 1) |     invoked from within | "eval {set y "a"b}""#,
            ),
            ("proc-first", proc_frame),
        ] {
            let frame = stdout
                .lines()
                .find(|line| line.starts_with(label))
                .expect(label);
            assert!(frame.ends_with(invocation), "{release}: {frame}");
        }
    }
}

#[test]
fn a_runtime_loop_keeps_the_procedure_relative_error_line() {
    let dir = scratch("loop-body-error-line");
    let path = write(
        &dir,
        "loop.tcl",
        r"proc simple {} {
    foreach outer {1} {
        error example
    }
}
proc nested {} {
    foreach outer {1} {
        error example
        foreach inner {1} {}
    }
}
proc continued {} {
    set r {}
    foreach outer {1 2} {
        if {$outer == 1} continue
        error example
        foreach inner {1} {}
    }
}
proc multiline {} {
    foreach outer {
        1
    } {
        error example
        foreach inner {1} {}
    }
}
proc preceded {} {
    foreach outer {1} \
        {
        error example
        foreach inner {1} {}
    }
}
foreach command {simple nested continued multiline preceded} {
    catch $command
    puts [string map [list \n { | }] $::errorInfo]
}
",
    );
    let mut expected = String::new();
    for (proc, line) in [
        ("simple", 3),
        ("nested", 3),
        ("continued", 5),
        ("multiline", 5),
        ("preceded", 3),
    ] {
        writeln!(
            expected,
            concat!(
                "example |     while executing | \"error example\" |     ",
                "(procedure \"{}\" line {}) |     invoked from within | \"{}\" |     ",
                "invoked from within | \"catch $command\""
            ),
            proc, line, proc
        )
        .expect("writes to a String");
    }
    for release in RELEASES {
        let (stdout, stderr, failed) = run(&path, release);
        assert!(!failed && stderr.is_empty(), "{release}: {stderr}");
        assert_eq!(stdout, expected, "{release}");
    }
}

#[test]
fn a_loop_in_an_eval_script_keeps_the_eval_command_line() {
    let dir = scratch("eval-loop-error-line");
    let path = write(
        &dir,
        "eval.tcl",
        r"proc p {} {
    catch {eval {
        foreach x {1} {
            error example
            foreach y {1} {}
        }
    }}
    puts [string map [list \n { | }] $::errorInfo]
}
p
",
    );
    let expected = concat!(
        "example |     while executing | \"error example\" |     (\"foreach\" body line 2) |     ",
        "invoked from within | \"foreach x {1} { |             error example | ",
        "            foreach y {1} {} |         }\" |     (\"eval\" body line 2) |     ",
        "invoked from within | \"eval { |         foreach x {1} { |             error example | ",
        "            foreach y {1} {} |         } |     }\"\n",
    );
    for release in RELEASES {
        let (stdout, stderr, failed) = run(&path, release);
        assert!(!failed && stderr.is_empty(), "{release}: {stderr}");
        assert_eq!(stdout, expected, "{release}");
    }
}

#[test]
fn startup_error_globals_follow_the_release() {
    let dir = scratch("startup");
    let path = write(
        &dir,
        "startup.tcl",
        concat!(
            "puts [info exists ::errorCode]/[info exists ::errorInfo]\n",
            "if {[info exists ::errorInfo]} {puts [string range $::errorInfo 0 80]}\n",
            "if {[info exists ::errorCode]} {puts $::errorCode}\n",
            "set rc [catch {error boom {real trace} {APP REAL}} message]\n",
            "puts [list $rc $message $::errorInfo $::errorCode]\n",
        ),
    );
    for release in RELEASES {
        let start = if release == "8.4" {
            "1/1\n\n\n"
        } else {
            "0/0\n"
        };
        assert_eq!(
            run(&path, release),
            (
                format!("{start}1 boom {{real trace}} {{APP REAL}}\n"),
                String::new(),
                false
            ),
            "{release}",
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_uncaught_error_reports_its_trace_and_where_in_the_file() {
    let dir = scratch("trace");
    let cases = [
        (
            "refusal.tcl",
            "source {no-script-for-2536.tcl}\n",
            "",
            "couldn't read file \"no-script-for-2536.tcl\": no such file or directory\n    while executing\n\"source {no-script-for-2536.tcl}\"\n    (file \"PATH\" line 1)\n",
        ),
        (
            "proc.tcl",
            "set x 1\n\nproc p {} {\n  error boom\n}\np\n",
            "",
            "boom\n    while executing\n\"error boom\"\n    (procedure \"p\" line 2)\n    \
             invoked from within\n\"p\"\n    (file \"PATH\" line 6)\n",
        ),
        (
            "break.tcl",
            "puts a\nbreak\n",
            "a\n",
            "invoked \"break\" outside of a loop\n    while executing\n\"break\"\n    \
             (file \"PATH\" line 2)\n",
        ),
        (
            "if.tcl",
            "if {1} {\n  break\n}\n",
            "",
            "invoked \"break\" outside of a loop\n    while executing\n\"if {1} {\n  break\n}\"\n    \
             (file \"PATH\" line 1)\n",
        ),
        (
            "return.tcl",
            "puts a\nreturn -code error boom\n",
            "a\n",
            "boom\n    while executing\n\"return -code error boom\"\n    (file \"PATH\" line 2)\n",
        ),
        (
            "code.tcl",
            "proc p {} {return -code 7 x}\np\n",
            "",
            "command returned bad code: 7\n    while executing\n\"p\"\n    (file \"PATH\" line 2)\n",
        ),
    ];
    for (name, source, stdout, stderr) in cases {
        let path = write(&dir, name, source);
        for release in RELEASES {
            assert_eq!(
                run(&path, release),
                (stdout.to_owned(), stderr.to_owned(), true),
                "{release}: {source}"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_sourced_script_adds_its_own_file_frame() {
    let dir = scratch("source");
    let inner = write(&dir, "inner.tcl", "proc q {} {error boom}\nq\n");
    let breaks = write(&dir, "breaks.tcl", "puts a\nbreak\n");
    let outer = write(
        &dir,
        "outer.tcl",
        &format!(
            "catch {{source {}}}\nputs $errorInfo\nset f {}\nsource $f\n",
            inner.display(),
            breaks.display()
        ),
    );
    let inner_path = inner.to_str().expect("a UTF-8 path");
    for release in RELEASES {
        let (stdout, stderr, failed) = run(&outer, release);
        assert_eq!(
            stdout,
            format!(
                "boom\n    while executing\n\"error boom\"\n    (procedure \"q\" line 1)\n    \
                 invoked from within\n\"q\"\n    (file \"{inner_path}\" line 2)\n    \
                 invoked from within\n\"source {inner_path}\"\na\n"
            ),
            "{release}"
        );
        assert_eq!(
            stderr,
            "invoked \"break\" outside of a loop\n    while executing\n\"source $f\"\n    \
             (file \"PATH\" line 4)\n",
            "{release}"
        );
        assert!(failed, "{release}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_long_path_is_cut_as_each_release_cuts_it() {
    let dir = scratch("long");
    let nested = dir.join("d".repeat(80)).join("e".repeat(80));
    std::fs::create_dir_all(&nested).expect("creates the nested directory");
    let path = write(&nested, "long.tcl", "error boom\n");
    let full = path.to_str().expect("a UTF-8 path");
    let cut = &full[..150];
    for release in RELEASES {
        let output = Command::new(env!("CARGO_BIN_EXE_tclvm"))
            .args(["--tcl-version", release])
            .arg(&path)
            .output()
            .expect("run tclvm");
        let stderr = String::from_utf8_lossy(&output.stderr);
        let ellipsis = if release == "8.4" { "" } else { "..." };
        assert!(
            stderr.ends_with(&format!("    (file \"{cut}{ellipsis}\" line 1)\n")),
            "{release}: {stderr}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_command_that_does_not_parse_reports_where_in_the_file_it_is() {
    // 8.4 and 8.5 quote the rest of the script from the malformed command on.
    let dir = scratch("parse");
    let cases = [
        (
            "first.tcl",
            "set x {\n",
            "",
            "missing close-brace\n    while executing\n\"set x {\"\n    (file \"PATH\" line 1)\n",
        ),
        (
            "later.tcl",
            "puts a\n\nset x \"abc\n",
            "a\n",
            "missing \"\n    while executing\n\"set x \"\"\n    (file \"PATH\" line 3)\n",
        ),
    ];
    for (name, source, stdout, stderr) in cases {
        let path = write(&dir, name, source);
        for release in ["8.6", "9.0", "9.1"] {
            assert_eq!(
                run(&path, release),
                (stdout.to_owned(), stderr.to_owned(), true),
                "{release}: {source}"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// #2125: `-nocase` (and `-indices`, `-index`, `-subindices`) arrive in 8.5,
/// `-bisect` and `lsort -stride` in 8.6, `lsearch -stride` in 9.0. Each
/// release accepts its own options, enumerates them when it rejects one and
/// resolves an abbreviation among them (8.4 reads `-no` as `-not`).
#[test]
fn lsort_and_lsearch_take_the_options_of_their_release() {
    let dir = scratch("list-options");
    let path = write(
        &dir,
        "options.tcl",
        concat!(
            "foreach script {\n",
            "    {lsort -nocase {b A}}\n",
            "    {lsort -zzz {b a}}\n",
            "    {lsort -stride 2 {b 1 a 2}}\n",
            "    {lsearch -nocase {b A} a}\n",
            "    {lsearch -no {b a} a}\n",
            "    {lsearch -bisect {a b} a}\n",
            "    {lsearch -stride 2 {b 1 a 2} a}\n",
            "    {lsearch -zzz {b a} a}\n",
            "} {\n",
            "    set rc [catch $script result]\n",
            "    puts \"$rc $result\"\n",
            "}\n",
        ),
    );
    for (release, stdout) in [
        (
            "8.4",
            concat!(
                "1 bad option \"-nocase\": must be -ascii, -command, -decreasing, -dictionary, -increasing, -index, -integer, -real, or -unique\n",
                "1 bad option \"-zzz\": must be -ascii, -command, -decreasing, -dictionary, -increasing, -index, -integer, -real, or -unique\n",
                "1 bad option \"-stride\": must be -ascii, -command, -decreasing, -dictionary, -increasing, -index, -integer, -real, or -unique\n",
                "1 bad option \"-nocase\": must be -all, -ascii, -decreasing, -dictionary, -exact, -glob, -increasing, -inline, -integer, -not, -real, -regexp, -sorted, or -start\n",
                "0 0\n",
                "1 bad option \"-bisect\": must be -all, -ascii, -decreasing, -dictionary, -exact, -glob, -increasing, -inline, -integer, -not, -real, -regexp, -sorted, or -start\n",
                "1 bad option \"-stride\": must be -all, -ascii, -decreasing, -dictionary, -exact, -glob, -increasing, -inline, -integer, -not, -real, -regexp, -sorted, or -start\n",
                "1 bad option \"-zzz\": must be -all, -ascii, -decreasing, -dictionary, -exact, -glob, -increasing, -inline, -integer, -not, -real, -regexp, -sorted, or -start\n",
            ),
        ),
        (
            "8.5",
            concat!(
                "0 A b\n",
                "1 bad option \"-zzz\": must be -ascii, -command, -decreasing, -dictionary, -increasing, -index, -indices, -integer, -nocase, -real, or -unique\n",
                "1 bad option \"-stride\": must be -ascii, -command, -decreasing, -dictionary, -increasing, -index, -indices, -integer, -nocase, -real, or -unique\n",
                "0 1\n",
                "1 ambiguous option \"-no\": must be -all, -ascii, -decreasing, -dictionary, -exact, -glob, -increasing, -index, -inline, -integer, -nocase, -not, -real, -regexp, -sorted, -start, or -subindices\n",
                "1 bad option \"-bisect\": must be -all, -ascii, -decreasing, -dictionary, -exact, -glob, -increasing, -index, -inline, -integer, -nocase, -not, -real, -regexp, -sorted, -start, or -subindices\n",
                "1 bad option \"-stride\": must be -all, -ascii, -decreasing, -dictionary, -exact, -glob, -increasing, -index, -inline, -integer, -nocase, -not, -real, -regexp, -sorted, -start, or -subindices\n",
                "1 bad option \"-zzz\": must be -all, -ascii, -decreasing, -dictionary, -exact, -glob, -increasing, -index, -inline, -integer, -nocase, -not, -real, -regexp, -sorted, -start, or -subindices\n",
            ),
        ),
        (
            "8.6",
            concat!(
                "0 A b\n",
                "1 bad option \"-zzz\": must be -ascii, -command, -decreasing, -dictionary, -increasing, -index, -indices, -integer, -nocase, -real, -stride, or -unique\n",
                "0 a 2 b 1\n",
                "0 1\n",
                "1 ambiguous option \"-no\": must be -all, -ascii, -bisect, -decreasing, -dictionary, -exact, -glob, -increasing, -index, -inline, -integer, -nocase, -not, -real, -regexp, -sorted, -start, or -subindices\n",
                "0 0\n",
                "1 bad option \"-stride\": must be -all, -ascii, -bisect, -decreasing, -dictionary, -exact, -glob, -increasing, -index, -inline, -integer, -nocase, -not, -real, -regexp, -sorted, -start, or -subindices\n",
                "1 bad option \"-zzz\": must be -all, -ascii, -bisect, -decreasing, -dictionary, -exact, -glob, -increasing, -index, -inline, -integer, -nocase, -not, -real, -regexp, -sorted, -start, or -subindices\n",
            ),
        ),
        (
            "9.0",
            concat!(
                "0 A b\n",
                "1 bad option \"-zzz\": must be -ascii, -command, -decreasing, -dictionary, -increasing, -index, -indices, -integer, -nocase, -real, -stride, or -unique\n",
                "0 a 2 b 1\n",
                "0 1\n",
                "1 ambiguous option \"-no\": must be -all, -ascii, -bisect, -decreasing, -dictionary, -exact, -glob, -increasing, -index, -inline, -integer, -nocase, -not, -real, -regexp, -sorted, -start, -stride, or -subindices\n",
                "0 0\n",
                "0 2\n",
                "1 bad option \"-zzz\": must be -all, -ascii, -bisect, -decreasing, -dictionary, -exact, -glob, -increasing, -index, -inline, -integer, -nocase, -not, -real, -regexp, -sorted, -start, -stride, or -subindices\n",
            ),
        ),
        (
            "9.1",
            concat!(
                "0 A b\n",
                "1 bad option \"-zzz\": must be -ascii, -command, -decreasing, -dictionary, -increasing, -index, -indices, -integer, -nocase, -real, -stride, or -unique\n",
                "0 a 2 b 1\n",
                "0 1\n",
                "1 ambiguous option \"-no\": must be -all, -ascii, -bisect, -decreasing, -dictionary, -exact, -glob, -increasing, -index, -inline, -integer, -nocase, -not, -real, -regexp, -sorted, -start, -stride, or -subindices\n",
                "0 0\n",
                "0 2\n",
                "1 bad option \"-zzz\": must be -all, -ascii, -bisect, -decreasing, -dictionary, -exact, -glob, -increasing, -index, -inline, -integer, -nocase, -not, -real, -regexp, -sorted, -start, -stride, or -subindices\n",
            ),
        ),
    ] {
        assert_eq!(
            run(&path, release),
            (stdout.to_owned(), String::new(), false),
            "{release}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The stderr `tclsh` reports for a script on each of some releases.
type Expectation = (&'static [&'static str], &'static str);

/// Scripts whose error passes through nested commands, each with what every
/// release reports: tclsh 8.4.20 through 9.1.0's, the path written `PATH`.
const NESTED_CASES: [(&str, &str, &[Expectation]); 14] = [
    (
        "statement.tcl",
        "proc p {} {error boom}\nexpr {[p] && 1}\n",
        &[
            (
                &["8.4"],
                "boom\n    while executing\n\"error boom\"\n    \
                 (procedure \"p\" line 1)\n    invoked from within\n\"p\"\n    \
                 (file \"PATH\" line 1)\n",
            ),
            (
                &["8.5", "8.6", "9.0", "9.1"],
                "boom\n    while executing\n\"error boom\"\n    \
                 (procedure \"p\" line 1)\n    invoked from within\n\"p\"\n    \
                 invoked from within\n\"expr {[p] && 1}\"\n    \
                 (file \"PATH\" line 2)\n",
            ),
        ],
    ),
    (
        "expr.tcl",
        "proc p {} {error boom}\nset w [expr {[p]}]\n",
        &[
            (
                &["8.4"],
                "boom\n    while executing\n\"error boom\"\n    \
                 (procedure \"p\" line 1)\n    invoked from within\n\"p\"\n    \
                 (file \"PATH\" line 1)\n",
            ),
            (
                &["8.5", "8.6", "9.0", "9.1"],
                "boom\n    while executing\n\"error boom\"\n    \
                 (procedure \"p\" line 1)\n    invoked from within\n\"p\"\n    \
                 invoked from within\n\"expr {[p]}\"\n    \
                 invoked from within\n\"set w [expr {[p]}]\"\n    \
                 (file \"PATH\" line 2)\n",
            ),
        ],
    ),
    (
        "nested.tcl",
        "proc p {} {error boom}\nset w [list y [expr {[p]}]]\n",
        &[
            (
                &["8.4"],
                "boom\n    while executing\n\"error boom\"\n    \
                 (procedure \"p\" line 1)\n    invoked from within\n\"p\"\n    \
                 (file \"PATH\" line 1)\n",
            ),
            (
                &["8.5", "8.6", "9.0", "9.1"],
                "boom\n    while executing\n\"error boom\"\n    \
                 (procedure \"p\" line 1)\n    invoked from within\n\"p\"\n    \
                 invoked from within\n\"expr {[p]}\"\n    \
                 invoked from within\n\"list y [expr {[p]}]\"\n    \
                 invoked from within\n\"set w [list y [expr {[p]}]]\"\n    \
                 (file \"PATH\" line 2)\n",
            ),
        ],
    ),
    (
        "if.tcl",
        "proc p {} {error boom}\nif {[p]} {}\n",
        &[
            (
                &["8.4"],
                "boom\n    while executing\n\"error boom\"\n    \
                 (procedure \"p\" line 1)\n    invoked from within\n\"p\"\n    \
                 (file \"PATH\" line 1)\n",
            ),
            (
                &["8.5", "8.6", "9.0", "9.1"],
                "boom\n    while executing\n\"error boom\"\n    \
                 (procedure \"p\" line 1)\n    invoked from within\n\"p\"\n    \
                 invoked from within\n\"if {[p]} {}\"\n    (file \"PATH\" line 2)\n",
            ),
        ],
    ),
    (
        "while.tcl",
        "proc p {} {error boom}\nwhile {[p]} {}\n",
        &[
            (
                &["8.4"],
                "boom\n    while executing\n\"error boom\"\n    \
                 (procedure \"p\" line 1)\n    invoked from within\n\"p\"\n    \
                 (file \"PATH\" line 1)\n",
            ),
            (
                &["8.5", "8.6", "9.0", "9.1"],
                "boom\n    while executing\n\"error boom\"\n    \
                 (procedure \"p\" line 1)\n    invoked from within\n\"p\"\n    \
                 invoked from within\n\"while {[p]} {}\"\n    (file \"PATH\" line 2)\n",
            ),
        ],
    ),
    (
        "eval.tcl",
        "proc p {} {error boom}\neval {set w [list y [p]]}\n",
        &[
            (
                &["8.4", "8.5"],
                "boom\n    while executing\n\"error boom\"\n    \
                 (procedure \"p\" line 1)\n    invoked from within\n\"p\"\n    \
                 invoked from within\n\"list y [p]\"\n    \
                 invoked from within\n\"set w [list y [p]]\"\n    \
                 (\"eval\" body line 1)\n    \
                 invoked from within\n\"eval {set w [list y [p]]}\"\n    \
                 (file \"PATH\" line 2)\n",
            ),
            (
                &["8.6", "9.0", "9.1"],
                "boom\n    while executing\n\"error boom\"\n    \
                 (procedure \"p\" line 1)\n    invoked from within\n\"p\"\n    \
                 (\"eval\" body line 1)\n    \
                 invoked from within\n\"eval {set w [list y [p]]}\"\n    \
                 (file \"PATH\" line 2)\n",
            ),
        ],
    ),
    (
        "proc.tcl",
        "proc p {} {error boom}\nproc q {} {eval {set w [expr {[p]}]}}\nq\n",
        &[
            (
                &["8.4"],
                "boom\n    while executing\n\"error boom\"\n    \
                 (procedure \"p\" line 1)\n    invoked from within\n\"p\"\n    \
                 (\"eval\" body line 1)\n    (procedure \"q\" line 1)\n    \
                 invoked from within\n\"q\"\n    (file \"PATH\" line 3)\n",
            ),
            (
                &["8.5"],
                "boom\n    while executing\n\"error boom\"\n    \
                 (procedure \"p\" line 1)\n    invoked from within\n\"p\"\n    \
                 invoked from within\n\"expr {[p]}\"\n    \
                 invoked from within\n\"set w [expr {[p]}]\"\n    \
                 (\"eval\" body line 1)\n    \
                 invoked from within\n\"eval {set w [expr {[p]}]}\"\n    \
                 (procedure \"q\" line 1)\n    invoked from within\n\"q\"\n    \
                 (file \"PATH\" line 3)\n",
            ),
            (
                &["8.6", "9.0", "9.1"],
                "boom\n    while executing\n\"error boom\"\n    \
                 (procedure \"p\" line 1)\n    invoked from within\n\"p\"\n    \
                 (\"eval\" body line 1)\n    \
                 invoked from within\n\"eval {set w [expr {[p]}]}\"\n    \
                 (procedure \"q\" line 1)\n    invoked from within\n\"q\"\n    \
                 (file \"PATH\" line 3)\n",
            ),
        ],
    ),
    (
        "lines.tcl",
        "proc p {} {error boom}\nproc s {} {\n  set y [list a [set z 1\np]]\n}\ns\n",
        &[(
            &["8.4", "8.5", "8.6", "9.0", "9.1"],
            "boom\n    while executing\n\"error boom\"\n    \
                 (procedure \"p\" line 1)\n    invoked from within\n\"p\"\n    \
                 (procedure \"s\" line 3)\n    invoked from within\n\"s\"\n    \
                 (file \"PATH\" line 6)\n",
        )],
    ),
    (
        "dupword.tcl",
        "proc p {} {global n; if {[incr n] == 2} {error boom}}\nset n 0\n\
         proc s {} {\n  list [set z 1\np] [set z 1\np]\n}\ns\n",
        &[(
            &["8.4", "8.5", "8.6", "9.0", "9.1"],
            "boom\n    while executing\n\"error boom\"\n    \
                 (procedure \"p\" line 1)\n    invoked from within\n\"p\"\n    \
                 (procedure \"s\" line 4)\n    invoked from within\n\"s\"\n    \
                 (file \"PATH\" line 8)\n",
        )],
    ),
    (
        "dupscript.tcl",
        "proc p {} {global n; if {[incr n] == 2} {error boom}}\nset n 0\n\
         proc s {} {\n  set y [list [set z 1\np] [set z 1\np]]\n}\ns\n",
        &[(
            &["8.4", "8.5", "8.6", "9.0", "9.1"],
            "boom\n    while executing\n\"error boom\"\n    \
                 (procedure \"p\" line 1)\n    invoked from within\n\"p\"\n    \
                 (procedure \"s\" line 4)\n    invoked from within\n\"s\"\n    \
                 (file \"PATH\" line 8)\n",
        )],
    ),
    (
        "dupcommand.tcl",
        "proc p {args} {global n; if {[incr n] == 2} {error boom}}\nset n 0\n\
         proc s {} {\n  set y [list [p {\n}] [p {\n}]]\n}\ns\n",
        &[(
            &["8.4", "8.5", "8.6", "9.0", "9.1"],
            "boom\n    while executing\n\"error boom\"\n    \
                 (procedure \"p\" line 1)\n    invoked from within\n\"p {\n}\"\n    \
                 (procedure \"s\" line 3)\n    invoked from within\n\"s\"\n    \
                 (file \"PATH\" line 8)\n",
        )],
    ),
    (
        "duptop.tcl",
        "proc p {} {global n; if {[incr n] == 2} {error boom}}\nset n 0\n\
         list [set z 1\np] [set z 1\np]\n",
        &[(
            &["8.4", "8.5", "8.6", "9.0", "9.1"],
            "boom\n    while executing\n\"error boom\"\n    \
                 (procedure \"p\" line 1)\n    invoked from within\n\"p\"\n    \
                 invoked from within\n\"list [set z 1\np] [set z 1\np]\"\n    \
                 (file \"PATH\" line 3)\n",
        )],
    ),
    (
        "fold.tcl",
        "set y [list y [expr {1/0}]]\n",
        &[(
            &["8.4", "8.5", "8.6", "9.0", "9.1"],
            "divide by zero\n    while executing\n\"expr {1/0}\"\n    \
                 invoked from within\n\"list y [expr {1/0}]\"\n    \
                 invoked from within\n\"set y [list y [expr {1/0}]]\"\n    \
                 (file \"PATH\" line 1)\n",
        )],
    ),
    (
        "foldif.tcl",
        "if {1/0} {}\n",
        &[(
            &["8.4", "8.5", "8.6", "9.0", "9.1"],
            "divide by zero\n    while executing\n\"if {1/0} {}\"\n    \
                 (file \"PATH\" line 1)\n",
        )],
    ),
];

/// A command substitution in an expression or a substituted script, and an
/// expression C folds: each command enclosing it logs as the release
/// evaluates that command. A statement the release evaluates directly logs
/// every level from 8.5; 8.4 keeps an expression's substitution error logged
/// up to a procedure boundary; 8.4 and 8.5 evaluate an `eval` body directly.
#[test]
fn a_nested_error_logs_each_level_the_release_evaluates() {
    let dir = scratch("nested");
    for (name, source, expectations) in NESTED_CASES {
        let path = write(&dir, name, source);
        for (releases, stderr) in expectations {
            for release in *releases {
                assert_eq!(
                    run(&path, release),
                    (String::new(), (*stderr).to_owned(), true),
                    "{release}: {source}"
                );
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// #2430: `string cat` arrives in 8.6 and `string reverse` in 8.5. Before
/// then the subcommand raises, so bytecode leaves the call to run rather
/// than folding it to the later release's value.
#[test]
fn a_string_subcommand_the_release_lacks_raises_rather_than_folds() {
    let dir = scratch("subcommand-surface");
    let path = write(
        &dir,
        "surface.tcl",
        concat!(
            "proc p {} {\n",
            "    if {[catch {set x [string cat a b c]}]} {set x abcdef}\n",
            "    return [string length $x]\n",
            "}\n",
            "puts [p]\n",
            "puts [catch {puts [string cat a b c]}]\n",
            "puts [catch {puts [list [string cat a b c]]}]\n",
            "puts [catch {puts [string reverse abc]}]\n",
        ),
    );
    for (release, stdout) in [
        ("8.4", "6\n1\n1\n1\n"),
        ("8.5", "6\n1\n1\ncba\n0\n"),
        ("8.6", "3\nabc\n0\nabc\n0\ncba\n0\n"),
        ("9.0", "3\nabc\n0\nabc\n0\ncba\n0\n"),
        ("9.1", "3\nabc\n0\nabc\n0\ncba\n0\n"),
    ] {
        assert_eq!(
            run(&path, release),
            (stdout.to_owned(), String::new(), false),
            "{release}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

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

//! How the VM's time grows with a namespace's depth, a package's versions and
//! a procedure's returns.
//!
//! Each script times itself on an input and on one four times as long, so work
//! done once per item takes about four times as long and work repeated for
//! every pair takes sixteen.

const LIMIT: f64 = 9.0;

fn run(profile: &str, script: &str) -> String {
    crate::install_surfaces();
    let mut vm = crate::fixture::distribution(tcl_vm::test_support::profile(profile));
    let result = vm.eval_source_directly(script).expect("runs");
    result.result.to_str().to_string()
}

/// Assert that `setup` followed by `body`, both reading `$n`, takes less than
/// [`LIMIT`] times as long for `4 * count` as for `count`.
fn assert_grows_with(count: usize, setup: &str, body: &str) {
    let script = format!(
        "proc measure n {{\n{setup}\nset start [clock microseconds]\n{body}\n\
         expr {{[clock microseconds] - $start}}\n}}\n\
         set small [measure {count}]\nset large [measure {large}]\n\
         list $small $large\n",
        large = count * 4
    );
    let times: Vec<f64> = run("tcl9.0", &script)
        .split(' ')
        .map(|time| time.parse().expect("microseconds"))
        .collect();
    // A small run within the clock's noise says nothing about growth.
    let growth = times[1] / times[0].max(5_000.0);
    assert!(
        growth < LIMIT,
        "{times:?} for {count}: {growth:.1} times\n{body}"
    );
}

/// #2974: `package require` reads its requirement once, not once per version.
#[test]
fn package_selection_grows_with_the_versions() {
    assert_grows_with(
        200,
        "for {set i 0} {$i < $n} {incr i} {package ifneeded p$n 1.$i \"package provide p$n 1.$i\"}",
        "for {set i 0} {$i < 10} {incr i} {package require p$n 1; package forget p$n; \
         for {set k 0} {$k < $n} {incr k 20} {package ifneeded p$n 1.$k \"package provide p$n 1.$k\"}}",
    );
}

/// #2980: a namespace path is walked once, and a deep namespace costs later
/// definitions nothing.
#[test]
fn namespace_creation_grows_with_the_depth() {
    assert_grows_with(
        200,
        "set path [string repeat ::n$n $n]",
        "namespace eval $path {}\nproc after$n {} {}",
    );
}

/// #2989: the block an exit jumps to is found once per procedure.
#[test]
fn procedure_compilation_grows_with_the_returns() {
    assert_grows_with(
        10,
        "set b {}; for {set i 0} {$i < $n} {incr i} {append b \"if {\\$x == $i} {return $i}\\n\"}",
        "proc returns$n x $b\nreturns$n 3",
    );
}

/// #2978: compiling a scanner such as the SCF loader's, one loop over nested
/// tests and inner loops, costs each statement once.
#[test]
fn scanner_compilation_grows_with_its_body() {
    assert_grows_with(
        8,
        "set b \"set i 0; set d 0; set out {}\\nwhile {\\$i < \\$n} {\\n set c \\[string index \\$s \\$i\\]\\n\"
for {set k 0} {$k < $n} {incr k} {append b \"if {\\$c eq {$k}} {\\n incr d\\n foreach w \\[split \\$s ,\\] \\
{if {\\$w eq {$k}} {lappend out \\[string range \\$w 1 end\\]; break}}\\n} elseif {\\$d == $k} {set d 0}\\n\"}
append b \"incr i\\n}\\nreturn \\$out\"",
        "proc scan$n {s n} $b\nscan$n a,b 1",
    );
}

/// #2985: a sourced file already in the release's own form is not converted
/// character by character, and one that is not still is.
#[test]
fn sourced_text_keeps_every_character() {
    let file = std::env::temp_dir().join(format!("2985-sourced-{}.tcl", std::process::id()));
    std::fs::write(
        &file,
        "set plain abc; set wide \u{e9}\u{20ac}; set far \u{1f600}\n",
    )
    .expect("write the script");
    let script = format!(
        "source -encoding utf-8 {{{}}}\n\
         list [string length $plain] [string length $wide] [scan $wide %c%c] [string length $far]",
        file.display()
    );
    assert_eq!(run("tcl8.6", &script), "3 2 {233 8364} 2");
    assert_eq!(run("tcl9.0", &script), "3 2 {233 8364} 1");
    std::fs::remove_file(&file).expect("remove the script");
}

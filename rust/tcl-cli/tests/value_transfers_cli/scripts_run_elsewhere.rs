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
//! W210 in scripts that another command or procedure runs. `§` marks each
//! read that is reported.

use super::named_issues::{check, unmarked};
use super::{RELEASES, check_w210_on};

/// Programs whose `catch` or event loop keeps the error from `tclsh`'s output.
fn check_reported(releases: &[&str], programs: &[&str]) {
    let cases: Vec<_> = programs.iter().map(|text| unmarked(text)).collect();
    check_w210_on(releases, &cases);
}

#[test]
fn w210_a_script_that_a_caught_command_runs_elsewhere_3590() {
    check_reported(
        &RELEASES,
        &[
            "catch {after 0 {puts §$x}}",
            "catch {after idle {puts §$x}}",
            "catch {uplevel #0 {puts §$x}}",
            "catch {namespace eval q {puts §$x}}",
            "proc p {} {catch {uplevel #0 {puts §$x}}}",
            "proc p {} {catch {namespace eval q {puts §$x}}}",
            "catch {after 0 {puts §$x}} msg\nputs $msg",
            "if {[catch {uplevel #0 {puts §$x}} msg]} {puts $msg}",
            "catch {after 0 {catch {puts §$x}}}",
        ],
    );
}

#[test]
fn w210_a_caught_script_whose_variable_may_be_set_3590() {
    check_reported(
        &RELEASES,
        &[
            "catch {proc f {} {puts §$x}}",
            "catch {after 0 {set x 1; puts $x}}",
            "catch {after 0 {puts $argv0}}",
            "catch {after 0 {puts $env(HOME)}}",
            "catch {after 0 {if {[info exists x]} {puts $x}}}",
            "catch {after 0 {foreach x {1 2} {puts $x}}}",
            "catch {after 0 {puts $x}}\nset x 1",
            "catch {after 0 {puts $x}}\nproc f {} {global x; set x 2}",
            "catch {namespace eval q {set x 1; puts $x}}",
        ],
    );
}

#[test]
fn w210_the_body_of_a_procedure_another_procedure_defines_3593() {
    check(
        "8.4",
        &[
            "proc define {name params body} {\n    proc $name $params $body\n}\n\
             define show {text} {\n    set line $text\n    puts $line\n}\nshow hello",
            "proc store {name body} {lappend ::bodies $name $body}\n\
             proc build {} {foreach {n b} $::bodies {proc $n {text} $b}}\n\
             store show {puts $text}\nbuild\nshow a",
            "proc run {body} {uplevel 1 $body}\nrun {puts §$text}",
            "proc run {name body} {proc $name {} {}; uplevel 1 $body}\nrun a {puts §$text}",
        ],
    );
}

#[test]
fn w210_a_script_that_a_procedure_runs_for_its_caller() {
    check(
        "8.4",
        &[
            "proc w s {uplevel 1 $s}\nproc u {a b} {w $b}\nu x {puts §$opt}",
            "proc r {v s} {upvar 1 $v f; set f 1; uplevel 1 $s}\n\
             proc u {a b} {r x $b}\nu myf {puts §$myf}",
            "proc r {v s} {upvar 1 $v f; set f 1; uplevel 1 $s}\nr myf {puts $myf}",
            "proc w s {uplevel 1 $s}\nset x 1\nw {puts $x}",
            "proc w s {uplevel 1 $s}\nw {set x 1; puts $x}",
            "proc w s {uplevel 1 {set x 1}; uplevel 1 $s}\nw {puts $x}",
            "proc w {l s} {uplevel 1 [list set $l 1]; uplevel 1 $s}\nw x {puts $x}",
            "proc w s {catch {uplevel 1 $s}}\nw {puts $x}",
            "proc w s {uplevel 1 $s}\ncatch {w {puts $x}}",
        ],
    );
}

#[test]
fn w210_a_script_that_a_procedure_never_runs() {
    check(
        "8.4",
        &[
            "proc w s {if {0} {uplevel 1 $s}}\nw {puts $x}",
            "proc w s {if {1} {} else {uplevel 1 $s}}\nw {puts $x}",
            "proc w s {while {0} {uplevel 1 $s}}\nw {puts $x}",
            "proc w s {return; uplevel 1 $s}\nw {puts $x}",
            "proc v s {uplevel 1 $s}\nproc w s {if {0} {v $s}}\nw {puts $x}",
            "proc w s {if {1} {uplevel 1 $s}}\nw {puts §$x}",
            "proc w s {if {0} {error a}; uplevel 1 $s}\nw {puts §$x}",
        ],
    );
}

#[test]
fn w210_a_detached_script_after_a_write_through_a_computed_name() {
    check_reported(
        &RELEASES,
        &[
            "set n [format %c 120]\nset $n 1\nafter 0 {puts $x}",
            "set n [format %c 120]\nset $n 1\ncatch {uplevel #0 {puts $x}}",
            "array set [format %c 120] {a 1}\nafter 0 {puts $x(a)}",
            "set n [format %c 120]\nputs $n\nafter 0 {puts §$x}",
            "proc p n {upvar 1 $n v; set v 1}\nset k [format %c 120]\np $k\nafter 0 {puts $x}",
            "proc p n {upvar 1 y$n v; set v 1}\np x\nafter 0 {puts $yx}",
            "proc p n {upvar 1 $n v; set v 1}\np y\nafter 0 {puts §$x}",
        ],
    );
}

#[test]
fn w210_a_loop_whose_condition_calls_a_procedure() {
    check(
        "8.4",
        &[
            "proc n {o} {return 1}\nwhile {[n opt]} {puts §$opt; break}",
            "proc n {o} {return 1}\nproc p {} {while {[n opt]} {puts §$opt; break}}\np",
            "proc n {} {return 1}\nwhile {[n] && §$x} {puts b}",
            "proc n {} {return 1}\nfor {set i 0} {$i < [n]} {incr i} {puts §$opt}",
            "proc n {o} {upvar 1 $o v; set v 1}\nwhile {[n opt]} {puts $opt; break}",
        ],
    );
}

#[test]
fn w210_the_script_of_dict_filter() {
    check(
        "8.5",
        &[
            "proc p {d} {dict filter $d script {k v} {expr {$k > $v}}}\np {2 1}",
            "proc p {d} {dict filter $d script {k v} {set t $k; expr {$t > §$z}}}\np {2 1}",
        ],
    );
}

#[test]
fn w210_a_package_variable_in_a_script_that_runs_later() {
    check_reported(
        &["8.6"],
        &[
            "after 0 {puts §$nope}",
            "bind . <1> {puts §$nope}",
            "bind . <Button-4> {if {!$tk_strictMotif} {puts a}}",
            "proc p {} {bind . <1> {puts $tk_version}}",
        ],
    );
}

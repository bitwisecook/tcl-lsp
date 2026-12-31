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

//! An object that is made again under its name, and a variable that is written
//! without its name: a rename of `sum` would change the call in front of only
//! one of the two classes, so it must be refused.

use tcl_compiler::analyser::Analyser;
use tcl_lsp_core::rename::rename_with_diagnosis;
use tcl_lsp_core::rename_check::{RenamedDocument, refusal};
use tcl_registry::CommandRegistry;

const CLASSES: &str = "oo::class create A {
    method sum {} {return a}
}
oo::class create B {
    method sum {} {return b}
}
proc n1 {} {return o}
proc quiet args {}
";

/// Whether the method `sum` of class `A` can be renamed.
fn can_rename(program: &str) -> bool {
    can_rename_at(program, 1)
}

/// Whether the method on `line` can be renamed.
fn can_rename_at(program: &str, line: u32) -> bool {
    let analysis = Analyser::new().analyse(program, "tcl8.6").clone();
    let registry = CommandRegistry::build_default();
    let dialect = tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
    let edits = rename_with_diagnosis(
        program,
        dialect,
        line,
        11,
        "fresh",
        &analysis,
        Some(&registry),
    );
    edits.is_ok_and(|edits| {
        let document = RenamedDocument {
            uri: "file:///main.tcl",
            source: program,
            dialect,
            analysis: &analysis,
            edits: edits.iter().map(|edit| edit.range).collect(),
        };
        refusal(&[document], "fresh").is_none()
    })
}

/// `change` between the constructor and the call, outside and inside of a
/// procedure and below an `if`.
fn programs(helpers: &str, change: &str) -> [String; 3] {
    let start = "set n o\nset o [A create ::ob]\n";
    [
        format!("{CLASSES}{helpers}\n{start}{change}\n$o sum\n"),
        format!("{CLASSES}{helpers}\nproc go {{}} {{\n{start}{change}\n$o sum\n}}\ngo\n"),
        format!("{CLASSES}{helpers}\n{start}if {{[llength $n]}} {{{change}}}\n$o sum\n"),
    ]
}

#[track_caller]
fn refused(helpers: &str, change: &str) {
    for program in programs(helpers, change) {
        assert!(!can_rename(&program), "{program}");
    }
}

#[track_caller]
fn renamed(helpers: &str, change: &str) {
    for program in programs(helpers, change) {
        assert!(can_rename(&program), "{program}");
    }
}

#[test]
fn an_object_that_is_made_again() {
    for change in [
        "$o destroy; B create $o",
        "rename $o {}; B create $o",
        "set p $o; $p destroy; B create $p",
        "set p [lindex [list $o] 0]; $p destroy; B create $p",
        "foreach p [list $o] {$p destroy; B create $p}",
        "set h(k) $o; $h(k) destroy; B create $h(k)",
        "foreach p [list $o] {oo::objdefine $p class B}",
    ] {
        refused("", change);
    }
    refused("proc remake p {$p destroy; B create $p}", "remake $o");
    refused("proc change p {oo::objdefine $p class B}", "change $o");
}

#[test]
fn a_variable_that_is_written_through_a_computed_name() {
    for change in [
        "set $n [B new]",
        "quiet [set $n [B new]]",
        "catch {set $n [B new]}",
        "foreach $n [list [B new]] {}",
        "foreach [n1] [list [B new]] {}",
        "lmap $n [list [B new]] {}",
        "lassign [list [B new]] $n",
        "upvar 0 $n q; set q [B new]",
        "upvar 0 o q; set q [B new]",
    ] {
        refused("", change);
    }
    refused("proc put {n v} {upvar 1 $n x; set x $v}", "put $n [B new]");
}

#[test]
fn a_variable_that_a_script_writes() {
    refused("", "set s {set o [B new]}; eval $s");
    refused("", "eval [list set $n [B new]]");
    refused(
        "proc put {n v} {uplevel 1 [list set $n $v]}",
        "put o [B new]",
    );
    refused("proc run s {uplevel 1 $s}", "run {set o [B new]}");
}

#[test]
fn changes_that_keep_the_object_as_it_is() {
    for change in [
        "",
        "$o destroy; A create $o",
        "set h($n) [B new]",
        "foreach p {1 2} {set q $p}",
        "eval {set p 1}",
        "B create other",
    ] {
        renamed("", change);
    }
    renamed(
        "proc run s {uplevel 1 $s}\nproc other {} {run {set o 1}}",
        "",
    );
}

#[test]
fn an_ensemble_with_a_subcommand_of_the_name() {
    for change in [
        "set $n ens",
        "set o ens",
        "if {[llength $argv]} {set o ens}",
    ] {
        let program = CLASSES.replacen("sum {} {return b}", "other {} {return b}", 1);
        let program = format!(
            "{program}namespace eval ens {{namespace ensemble create -map {{sum ::quiet}}}}\n\
             proc mk {{}} {{A new}}\nset o [mk]\nset n o\n{change}\n$o sum\n"
        );
        assert!(!can_rename(&program), "{program}");
    }
}

/// The method of the class that the object gets later: the call still has the
/// first class, so it keeps the old name.
#[test]
fn an_object_that_gets_the_renamed_class_under_another_name() {
    for change in [
        "set p $o; $p destroy; B create $p",
        "foreach p [list $o] {$p destroy; B create $p}",
        "set p $o; rename $p {}; B create $p",
        "set c B; oo::objdefine $o class $c",
    ] {
        let program = format!("{CLASSES}set o [A create ::ob]\n{change}\n$o sum\n");
        assert!(!can_rename_at(&program, 4), "{program}");
    }
    let program = format!("{CLASSES}set o [A new]\nset n b1\nB create $n\n$o sum\n");
    assert!(can_rename_at(&program, 4), "{program}");
}

const EMPTY_RESULTS: [(&str, &str); 7] = [
    ("proc mk f {if {$f} {return [A new]}}", "[mk 0]"),
    ("proc mk f {if {$f} {A new}}", "[mk 0]"),
    (
        "oo::class create F {method mk f {if {$f} {return [A new]}}}\nset f [F new]",
        "[$f mk 0]",
    ),
    (
        "proc mk f {if {$f == 1} {return [A new]} elseif {$f == 2} {return [A new]}}",
        "[mk 0]",
    ),
    ("proc mk f {switch $f {1 {return [A new]}}}", "[mk 0]"),
    ("proc mk f {while {$f} {return [A new]}}", "[mk 0]"),
    ("proc mk f {foreach x $f {return [A new]}}", "[mk {}]"),
];

/// A result that can be empty: the call then runs another command.
#[test]
fn an_empty_result_in_front_of_the_method() {
    let only = CLASSES.replacen("sum {} {return b}", "other {} {return b}", 1);
    for (made, value) in EMPTY_RESULTS {
        for other in [
            "proc unknown args {return $args}",
            "namespace eval n {proc unknown args {return $args}}",
            "proc un args {return $args}\nnamespace unknown un",
            "proc {} m {return $m}",
        ] {
            for call in [format!("{value} sum"), format!("set o {value}\n$o sum")] {
                let program = format!("{only}{made}\n{other}\n{call}\n");
                assert!(!can_rename(&program), "{program}");
            }
        }
        let program = format!("{only}{made}\nset o {value}\n$o sum\n");
        assert!(can_rename(&program), "{program}");
    }
    let program = format!("{only}proc unknown args {{}}\nset o [A new]\n$o sum\n");
    assert!(can_rename(&program), "{program}");
}

/// The name of a deleted object goes to a command that is no object.
#[test]
fn a_command_with_the_name_of_a_deleted_object() {
    let only = CLASSES.replacen("sum {} {return b}", "other {} {return b}", 1);
    for change in [
        "proc $o m {return $m}",
        "interp alias {} $o {} quiet",
        "rename quiet $o",
    ] {
        for delete in ["$o destroy", "rename $o {}"] {
            for call in ["$o sum", "proc use x {$x sum}\nuse $o"] {
                let program = format!("{only}set o [A create x]\n{delete}\n{change}\n{call}\n");
                assert!(!can_rename(&program), "{program}");
            }
        }
    }
    let program = format!("{only}set o [A new]\nset p x\nproc $p {{}} {{}}\n$o sum\n$o destroy\n");
    assert!(can_rename(&program), "{program}");
}

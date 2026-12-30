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

//! #3619: class operations that Tcl refuses every time they run. Each message
//! is measured in `evidence/tcl/tcloo-refused-operations.md`.

use tcl_diagnostics::analyser::Analyser;

fn findings(source: &str, dialect: &str) -> Vec<(String, String)> {
    crate::install_surfaces();
    Analyser::new()
        .analyse(source, dialect)
        .diagnostics
        .iter()
        .filter(|found| ["E002", "E003", "W159", "W308"].contains(&found.code.as_str()))
        .map(|found| (found.code.as_str().to_owned(), found.message.clone()))
        .collect()
}

/// The code each script draws, and the start of the message after "Tcl always
/// refuses this: " for W159.
fn check(dialect: &str, cases: &[(&str, &str, &str)]) {
    let mut wrong = Vec::new();
    for (source, code, message) in cases {
        let found = findings(source, dialect);
        let expected = found.first().is_some_and(|(drawn, text)| {
            drawn == code
                && (*code != "W159"
                    || text
                        .strip_prefix("Tcl always refuses this: ")
                        .is_some_and(|text| text.starts_with(message)))
        });
        if found.len() != 1 || !expected {
            wrong.push(format!(
                "{dialect}: {source}\n  wants {code} {message}\n  got {found:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

const EVERY_RELEASE: &[(&str, &str, &str)] = &[
    (
        "oo::class create A {method m {} {next}}\nA create a\na m\n",
        "W159",
        "no next method implementation",
    ),
    (
        "oo::class create A {constructor {} {next}}\nA create a\n",
        "W159",
        "no next constructor implementation",
    ),
    (
        "oo::class create B {}\noo::class create A {method m {} {nextto B}}\nA create a\na m\n",
        "W159",
        "method has no non-filter implementation by \"B\"",
    ),
    (
        "oo::class create A {}\noo::define A superclass A\n",
        "W159",
        "attempt to form circular dependency graph",
    ),
    (
        "oo::class create A {}\noo::define A mixin A\n",
        "W159",
        "may not mix a class into itself",
    ),
    (
        "oo::class create A {}\noo::class create B {superclass A}\noo::define A superclass B\n",
        "W159",
        "attempt to form circular dependency graph",
    ),
    (
        "oo::class create A {}\noo::class create B {superclass A A}\n",
        "W159",
        "class should only be a direct superclass once",
    ),
    (
        "oo::class create A {}\nA create x\noo::class create B {superclass x}\n",
        "W159",
        "only a class can be a superclass",
    ),
    (
        "oo::class create A {}\nA create x\nA create x\n",
        "W159",
        "can't create object \"x\": command already exists with that name",
    ),
    (
        "oo::class create A {}\noo::class create A {}\n",
        "W159",
        "can't create object \"A\": command already exists with that name",
    ),
    (
        "oo::class create A {}\nA create x\noo::define x {method m {} {}}\n",
        "W159",
        "x does not refer to a class",
    ),
    (
        "proc p {} {}\noo::copy p q\n",
        "W159",
        "p does not refer to an object",
    ),
    (
        "oo::class create A {}\nA create x\ninfo class methods x\n",
        "W159",
        "\"x\" is not a class",
    ),
    (
        "oo::class create A {}\ninfo class methdos A\n",
        "W159",
        "unknown or ambiguous subcommand \"methdos\"",
    ),
    (
        "oo::class create A {}\ninfo object methdos A\n",
        "W159",
        "unknown or ambiguous subcommand \"methdos\"",
    ),
    (
        "oo::class create A {}\noo::class create B {mixin -bogus A}\n",
        "W159",
        "unknown method \"-bogus\"",
    ),
    (
        "oo::class create A {variable a::b}\n",
        "W159",
        "invalid declared variable name \"a::b\": must not contain namespace separators",
    ),
    (
        "oo::class create A {variable a(b)}\n",
        "W159",
        "invalid declared variable name \"a(b)\": must not refer to an array element",
    ),
    (
        "oo::class create A {method m {} {my varname}}\nA create a\na m\n",
        "E002",
        "",
    ),
    (
        "oo::class create A {method m {} {}}\nset o [A new]\n$o destroy\n$o m\n",
        "W159",
        "the object in $o was destroyed before this call",
    ),
    (
        "oo::class create A {forward f string length}\nA create a\na f x y\n",
        "E003",
        "",
    ),
];

const SINCE_9_0: &[(&str, &str, &str)] = &[
    (
        "oo::class create A {method m {} {callback nope}}\nA create a\neval [a m]\n",
        "W308",
        "",
    ),
    (
        "oo::class create A {constructor {} {link nope}; method m {} {nope}}\nA create a\na m\n",
        "W308",
        "",
    ),
    (
        "oo::class create A {method m {} {myclass nope}}\nA create a\na m\n",
        "W308",
        "",
    ),
    (
        "oo::class create A {classmethod c {a} {}}\nA c\n",
        "E002",
        "",
    ),
    (
        "oo::class create A {method m {} {classvariable zz; puts $zz}}\nA create a\na m\n",
        "W159",
        "can't read \"zz\": no such variable",
    ),
    (
        "oo::configurable create A {property x -kind bogus}\n",
        "W159",
        "bad kind \"bogus\"",
    ),
    (
        "oo::configurable create A {property x -bogus 1}\n",
        "W159",
        "bad option \"-bogus\"",
    ),
    (
        "oo::configurable create A {property a::b}\n",
        "W159",
        "bad property name \"a::b\": must not contain namespace separators",
    ),
    (
        "oo::configurable create A {property x}\nA create a\na configure -x\n",
        "W159",
        "can't read \"x\": no such variable",
    ),
    (
        "oo::singleton create A {}\nA create x\n",
        "W159",
        "unknown method \"create\"",
    ),
    (
        "oo::abstract create A {}\nA new\n",
        "W159",
        "unknown method \"new\"",
    ),
];

#[test]
fn issue_3619_operations_every_release_refuses() {
    check("tcl8.6", EVERY_RELEASE);
    check("tcl9.0", EVERY_RELEASE);
}

#[test]
fn issue_3619_operations_tcl_9_refuses() {
    check("tcl9.0", SINCE_9_0);
}

/// tclsh 9.0.5 runs these scripts without an error.
#[test]
fn issue_3619_operations_tcl_accepts() {
    for source in [
        include_str!("refused_class_operations/accepted_definitions.tcl"),
        include_str!("refused_class_operations/accepted_calls.tcl"),
    ] {
        assert_eq!(findings(source, "tcl9.0"), []);
    }
}

/// A command that the pass cannot follow may rename or destroy anything.
#[test]
fn issue_3619_nothing_is_said_after_a_command_that_cannot_be_followed() {
    for between in [
        "source other.tcl",
        "rename x y",
        "if {$c} {x destroy}",
        "$cmd x",
    ] {
        let source = format!("oo::class create A {{}}\nA create x\n{between}\nA create x\n");
        let found = findings(&source, "tcl9.0");
        assert!(
            found.iter().all(|(code, _)| code != "W159"),
            "{between}: {found:?}"
        );
    }
}

/// The class of the object decides what follows a `next` in a mixin.
/// The class of the object may be known and its constructor still removes a
/// command that an earlier line made.
#[test]
fn a_constructor_that_reaches_commands_leaves_no_name_certain() {
    let source = |constructor: &str| {
        format!(
            "proc other {{}} {{rename x {{}}}}\noo::class create B {{}}\nB create x\n\
             oo::class create A {{constructor {{}} {{{constructor}}}}}\nA create y\nB create x\n"
        )
    };
    for (constructor, refused) in [
        ("other", 0),
        ("if {1} {rename ::x {}}", 0),
        ("set z [other]", 0),
        ("eval {rename ::x {}}", 0),
        ("set z 1; if {$z} {incr z}", 1),
    ] {
        let found = findings(&source(constructor), "tcl9.0");
        let count = found.iter().filter(|(code, _)| code == "W159").count();
        assert_eq!(count, refused, "{constructor}: {found:?}");
    }
}

#[test]
fn issue_3619_next_in_a_class_that_others_use_is_left_alone() {
    for source in [
        "oo::class create M {method m {} {next}}\nM create a\n\
         oo::class create C {mixin M; method m {} {}}\n",
        "oo::class create M {method m {} {next}}\n",
        "oo::class create M {method m {} {if {[self next] ne {}} {next}}}\nM create a\n",
        "oo::class create M {method m {} {next}}\nM create a\noo::objdefine a mixin M\n",
    ] {
        assert_eq!(findings(source, "tcl9.0"), [], "{source}");
    }
}

/// `create` makes a name in the current namespace.
#[test]
fn issue_3619_the_same_name_in_two_namespaces_is_free() {
    let source = "oo::class create A {}\nnamespace eval n {oo::class create A {}; A create x}\n\
                  namespace eval m {A create x}\n";
    assert_eq!(findings(source, "tcl9.0"), []);
}

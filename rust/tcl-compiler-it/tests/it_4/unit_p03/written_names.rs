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

//! Findings that rest on the names a program writes, where no run of it is
//! proved.

use tcl_diagnostics::issued::Issued;

struct Finding {
    start: u32,
    message: String,
    fix: Option<String>,
}

fn of_code<E>(found: &[Issued<E>], code: &str) -> Vec<Finding> {
    found
        .iter()
        .filter(|found| found.code.as_str() == code)
        .map(|found| Finding {
            start: found.span.start(),
            message: found.message.clone(),
            fix: found.fixes.first().map(|fix| fix.new_text.clone()),
        })
        .collect()
}

fn findings(source: &str, dialect: &str, code: &str) -> Vec<Finding> {
    use crate::unit_support::builders;
    crate::install_surfaces();
    let profile = tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile();
    let unit = builders::unit(source, dialect);
    let checks =
        tcl_irules::run_all_checks(&unit, builders::registry(dialect).facts(), Some(profile));
    let analysed = builders::analyse(source, dialect).diagnostics;
    let mut findings = of_code(&analysed, code);
    findings.extend(of_code(&checks, code));
    findings
}

fn count(source: &str, dialect: &str, code: &str) -> usize {
    findings(source, dialect, code).len()
}

/// tclsh 8.6 and 9.0 stop at `C new` with `invalid command name "C"`.
#[test]
fn a_destroyed_class_has_no_binding_at_a_later_call() {
    let class = "oo::class create C {\n    method m {} { return 1 }\n}\n";
    for dialect in ["tcl8.6", "tcl9.0"] {
        assert_eq!(
            count(&format!("{class}C destroy\nC new\n"), dialect, "W128"),
            1
        );
        assert_eq!(
            count(&format!("{class}C new\nC destroy\n"), dialect, "W128"),
            0
        );
    }
}

/// `CLASS create NAME` leaves a command `NAME`, wherever the class is defined.
#[test]
fn an_object_created_by_name_is_a_known_command() {
    for (method, expected) in [("create", 0), ("rename", 1)] {
        let source =
            format!("Shape {method} a 1\nShape {method} b 2\nforeach n {{a b}} {{ $n draw }}\n");
        assert_eq!(count(&source, "tcl9.0", "W307"), expected, "{method}");
    }
}

#[test]
fn a_path_joined_by_hand_draws_w201() {
    for dialect in ["tcl8.6", "tcl9.0"] {
        for (source, expected) in [
            ("proc f {x} { set p \"/tmp/$x\"; return $p }\n", 1),
            ("proc f {x} { set p \"http://$x/a\"; return $p }\n", 0),
            ("proc f {x} { set p \"see /tmp/$x\"; return $p }\n", 0),
            ("proc f {} { set p /tmp/x; return $p }\n", 0),
        ] {
            assert_eq!(count(source, dialect, "W201"), expected, "{source}");
        }
    }
}

/// tclsh stops there: `can't read "arr($i)": no such element in array`.
#[test]
fn a_braced_index_is_explained_where_its_read_fails() {
    let source = "set arr(k) 1\nset i k\nputs ${arr($i)}\n";
    for dialect in ["tcl8.6", "tcl9.0"] {
        let found = findings(source, dialect, "W216");
        assert_eq!(found.len(), 1, "{dialect}");
        assert_eq!(found[0].fix.as_deref(), Some("$arr($i)"));
    }
}

#[test]
fn a_constant_condition_is_quoted_as_written() {
    let source = "set n 1\nif $n { puts a } else { puts b }\n";
    let found = findings(source, "tcl9.0", "I230");
    assert_eq!(found.len(), 1);
    assert!(found[0].message.contains("'$n'"), "{}", found[0].message);
}

#[test]
fn a_global_written_in_an_event_moves_to_the_static_namespace() {
    let fixes = |body: &str| {
        let source = format!("when CLIENT_ACCEPTED {{\n    {body}\n}}\n");
        findings(&source, "f5-irules", "IRULE6001")
            .into_iter()
            .map(|found| found.fix)
            .collect::<Vec<_>>()
    };
    assert_eq!(fixes("set ::count 1"), [Some("static::count".to_owned())]);
    assert_eq!(fixes("global count"), [None]);
    assert_eq!(fixes("set static::count 1").len(), 0);
}

/// Tcl stops at line 1, and each later call fails in turn once it is right.
#[test]
fn a_failing_call_does_not_hide_later_miscounted_calls() {
    let source = "incr a b c\nputs hi\nproc h {} { string length a b }\n\
                  if {1} { incr a b c }\nset n [string length a b]\nincr a b\n";
    for dialect in ["tcl8.6", "tcl9.0"] {
        let lines: Vec<_> = findings(source, dialect, "E003")
            .iter()
            .map(|found| source[..found.start as usize].matches('\n').count() + 1)
            .collect();
        assert_eq!(lines, [1, 3, 4, 5], "{dialect}");
    }
    let rebound = "incr a b c\nputs hi\nproc string {args} {}\nstring length a b\n";
    assert_eq!(count(rebound, "tcl9.0", "E003"), 1);
}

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

//! Instances of classes that other documents write (#2613).

use std::sync::Arc;

use tcl_binding::declarations::{ClassDef, WorkspaceClassDefs};
use tcl_diagnostics::analyser::Analyser;

fn analyse(source: &str) -> tcl_diagnostics::analyser::AnalysisResult {
    crate::install_surfaces();
    Analyser::new().analyse(source, "tcl9.0")
}

fn classes(source: &str) -> std::collections::HashMap<String, ClassDef> {
    let result = analyse(source);
    let mut classes = result.external_class_contributions;
    classes.extend(result.all_classes);
    classes
}

/// Diagnostic codes `app` draws with `lib`'s classes in the workspace.
fn codes_with(lib: &[&str], app: &str) -> Vec<(String, u32)> {
    codes_with_in("tcl9.0", lib, app)
}

fn codes_with_in(dialect: &str, lib: &[&str], app: &str) -> Vec<(String, u32)> {
    let mut foreign = WorkspaceClassDefs::new();
    for source in lib {
        for (qname, class) in classes(source) {
            foreign.entry(qname).or_default().push(Arc::new(class));
        }
    }
    let result = Analyser::new()
        .with_workspace_class_defs(Some(Arc::new(foreign)))
        .analyse(app, dialect);
    let mut codes: Vec<(String, u32)> = result
        .diagnostics
        .iter()
        .filter(|d| matches!(d.code.as_str(), "W308" | "E002" | "E003" | "E005"))
        .map(|d| {
            let line = u32::try_from(app[..d.span.start() as usize].matches('\n').count())
                .unwrap_or(u32::MAX)
                + 1;
            (d.code.as_str().to_owned(), line)
        })
        .collect();
    codes.sort();
    codes
}

const STORE: &str = "oo::class create Store {\n    method put {k} { return $k }\n}\n";

/// tclsh 8.6.18 / 9.0.4: `unknown method "nosuch": must be destroy or
/// put` and `wrong # args: should be "::oo::Obj22 put k"`.
#[test]
fn an_instance_of_a_foreign_class_is_checked() {
    crate::install_surfaces();
    let app = "source lib.tcl\nset s [Store new]\n$s put a\n$s nosuch\n$s put\n";
    assert_eq!(
        codes_with(&[STORE], app),
        vec![("E002".to_owned(), 5), ("W308".to_owned(), 4)]
    );
    // With no workspace view the instance stays unchecked.
    assert!(
        !Analyser::new()
            .analyse(app, "tcl9.0")
            .diagnostics
            .iter()
            .any(|d| matches!(d.code.as_str(), "W308" | "E002"))
    );
}

/// The per-item path the language server runs reads the same view.
#[test]
fn the_per_item_path_checks_a_foreign_instance_too() {
    crate::install_surfaces();
    let mut foreign = WorkspaceClassDefs::new();
    for (qname, class) in classes(STORE) {
        foreign.entry(qname).or_default().push(Arc::new(class));
    }
    let app = "source lib.tcl\nset s [Store new]\n$s put a\n$s nosuch\n$s put\n";
    let result = Analyser::new()
        .with_workspace_class_defs(Some(Arc::new(foreign)))
        .analyse_per_item(app, "tcl9.0");
    let mut codes: Vec<&str> = result
        .diagnostics
        .iter()
        .map(|d| d.code.as_str())
        .filter(|c| matches!(*c, "W308" | "E002"))
        .collect();
    codes.sort_unstable();
    assert_eq!(codes, ["E002", "W308"]);
}

/// A correct call alone draws neither W308 nor W307 (#2609).
#[test]
fn a_correct_call_on_a_foreign_instance_is_clean() {
    crate::install_surfaces();
    assert_eq!(
        codes_with(&[STORE], "source lib.tcl\nset s [Store new]\n$s put a\n"),
        Vec::new()
    );
}

/// The abstentions the same-file check keeps hold for a foreign class: an
/// `unknown` handler, a superclass no document writes, a filter, a class
/// created twice, and an extension that only exists as `oo::define`.
#[test]
fn a_foreign_class_keeps_every_abstention() {
    crate::install_surfaces();
    let app = "set s [Store new]\n$s nosuch\n$s put\n";
    for lib in [
        "oo::class create Store { method put {k} {}; method unknown {args} {} }\n",
        "oo::class create Store { superclass Elsewhere; method put {k} {} }\n",
        "oo::class create Store { method put {k} {}; filter f; method f {args} { next {*}$args } }\n",
    ] {
        assert_eq!(
            codes_with(&[lib], app),
            vec![("E002".to_owned(), 3)],
            "{lib}"
        );
    }
    assert_eq!(
        codes_with(
            &[STORE, "oo::class create Store { method put {a b} {} }\n"],
            app
        ),
        Vec::new(),
        "re-created in another file"
    );
    assert_eq!(
        codes_with(&["oo::define Store { method put {k} {} }\n"], app),
        Vec::new(),
        "no seen document creates the class"
    );
}

/// A class this document creates is checked against its own definition,
/// as before any workspace view existed: another file reusing the name
/// (test fixtures, examples) must not switch the checks off here.
#[test]
fn a_locally_created_class_ignores_a_foreign_namesake() {
    crate::install_surfaces();
    let app =
        "oo::class create Store { method put {k} {} }\nset s [Store new]\n$s put a b\n$s nosuch\n";
    let other = "oo::class create Store { method put {a b} {}; method nosuch {} {} }\n";
    let expected = vec![("E003".to_owned(), 3), ("W308".to_owned(), 4)];
    assert_eq!(codes_with(&[], app), expected);
    assert_eq!(codes_with(&[other], app), expected);
}

/// An `oo::define` in a third file adds a member and a property; an
/// `unexport` there is ignored, since load order is unknown.
#[test]
fn a_foreign_extension_adds_members_but_takes_none_away() {
    crate::install_surfaces();
    let ext = "oo::define Store { method extra {} {}; unexport put }\n";
    let app = "set s [Store new]\n$s extra\n$s put a\n$s nosuch\n";
    assert_eq!(codes_with(&[STORE, ext], app), vec![("W308".to_owned(), 4)]);
}

/// A class this document extends with `oo::define` and another creates
/// reads as one class: the creation's members are not missing.
#[test]
fn a_local_extension_of_a_foreign_class_sees_its_members() {
    crate::install_surfaces();
    let app = "oo::define Store { method extra {} {} }\nset s [Store new]\n$s put a\n$s extra\n$s nosuch\n";
    assert_eq!(codes_with(&[STORE], app), vec![("W308".to_owned(), 5)]);
}

/// A command found before the foreign class answers `Store new`. tclsh 8.6.18
/// and 9.0.4 run each program with a nearer `Store` cleanly, and refuse the
/// last one with `unknown method "nosuch"`.
#[test]
fn a_nearer_command_hides_a_foreign_class() {
    for dialect in ["tcl", "tcl9.0"] {
        for (near, expected) in [
            ("proc Store {args} { return ::puts }", vec![]),
            ("interp alias {} ::app::Store {} ::make", vec![]),
            ("namespace import ::tools::Store", vec![]),
            ("variable unrelated", vec![("W308".to_owned(), 5)]),
        ] {
            let app = format!(
                "proc make {{args}} {{ return ::puts }}\nnamespace eval tools {{ proc Store {{args}} {{ return ::puts }}; namespace export Store }}\nnamespace eval app {{\n    {near}\n    proc run {{}} {{ [Store new] nosuch }}\n    run\n}}\n"
            );
            assert_eq!(
                codes_with_in(dialect, &[STORE], &app),
                expected,
                "{dialect}: {near}"
            );
        }
    }
}

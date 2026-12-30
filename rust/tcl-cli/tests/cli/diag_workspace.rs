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

//! `tcl diag` over several inputs, or one that sources others, is one program (#2613).

use super::*;

type Row = (String, String, u64, u64);

fn row(file: &str, code: &str, line: u64, column: u64) -> Row {
    (file.to_owned(), code.to_owned(), line, column)
}

/// `(file name, code, line, column)` of a report over `inputs` in `scratch`.
fn rows(scratch: &Scratch, inputs: &[&str]) -> Vec<Row> {
    let paths: Vec<String> = inputs
        .iter()
        .map(|name| scratch.0.join(name).display().to_string())
        .collect();
    let mut args = vec!["diag", "--json"];
    args.extend(paths.iter().map(String::as_str));
    let report: serde_json::Value =
        serde_json::from_slice(&run_tcl_allow_failure(&args)).expect("diag JSON");
    let mut out = Vec::new();
    for file in report.as_array().expect("report array") {
        let label = std::path::Path::new(file["file"].as_str().expect("file"))
            .file_name()
            .expect("file name")
            .to_string_lossy()
            .into_owned();
        for found in file["diagnostics"].as_array().expect("diagnostics") {
            out.push(row(
                &label,
                found["code"].as_str().expect("code"),
                found["line"].as_u64().expect("line"),
                found["column"].as_u64().expect("column"),
            ));
        }
    }
    out
}

/// #2613 (a): tclsh 8.6.18 / 9.0.4: `helper 1 2` fails `wrong # args: should
/// be "helper x"`.
#[test]
fn diag_shares_procs_across_inputs_and_sourced_files() {
    let scratch = Scratch::new("issue2613a");
    scratch.write("plib.tcl", "proc helper {x} { return $x }\n");
    scratch.write("papp.tcl", "source plib.tcl\nhelper 1\nhelper 1 2\n");
    let expected = vec![row("papp.tcl", "E003", 3, 10)];
    // The sourced file alone, then both named.
    assert_eq!(rows(&scratch, &["papp.tcl"]), expected);
    assert_eq!(rows(&scratch, &["papp.tcl", "plib.tcl"]), expected);
    // Named together without the `source`, the inputs are still one program.
    scratch.write("nosrc.tcl", "helper 1\nhelper 1 2\n");
    assert_eq!(
        rows(&scratch, &["nosrc.tcl", "plib.tcl"]),
        vec![row("nosrc.tcl", "E003", 2, 10)]
    );
    // A command no input defines stays unknown.
    scratch.write("typo.tcl", "helpr 1\n");
    assert_eq!(
        rows(&scratch, &["typo.tcl", "plib.tcl"]),
        vec![row("typo.tcl", "W123", 1, 1)]
    );
}

/// #2613 (b): tclsh 8.6.18 / 9.0.4: `unknown method "nosuch": must be destroy
/// or put`, `wrong # args: should be "::oo::Obj12 put k"`.
#[test]
fn diag_checks_instances_of_a_class_another_file_creates() {
    let scratch = Scratch::new("issue2613b");
    scratch.write(
        "lib.tcl",
        "oo::class create Store {\n    method put {k} { return $k }\n}\n",
    );
    scratch.write(
        "app.tcl",
        "source lib.tcl\nset s [Store new]\n$s put a\n$s nosuch\n$s put\n",
    );
    scratch.write("ok.tcl", "source lib.tcl\nset s [Store new]\n$s put a\n");
    assert_eq!(
        rows(&scratch, &["app.tcl", "ok.tcl"]),
        vec![row("app.tcl", "W308", 4, 4), row("app.tcl", "E002", 5, 1)]
    );
}

/// #2613 (b)'s abstentions: what makes a same-file class unknowable makes a
/// foreign one unknowable too, and an `oo::define` in another file adds and
/// exports members. tclsh 8.6.18 / 9.0.4 run `$s anything` clean under the
/// `unknown` method and under the filter, and fail only `$s extra 1` in the
/// extended class, for its number of arguments.
#[test]
fn diag_keeps_every_abstention_for_a_foreign_class() {
    let app = "source lib.tcl\nset s [Store new]\n$s anything\n";
    for (i, lib) in [
        "oo::class create Store { method unknown {args} {} }\n",
        "oo::class create Store { superclass Elsewhere }\n",
        "oo::class create Store { filter f; method f {args} { return } }\n",
    ]
    .into_iter()
    .enumerate()
    {
        let dir = Scratch::new(&format!("issue2613-abstain-{i}"));
        dir.write("lib.tcl", lib);
        dir.write("app.tcl", app);
        assert!(
            !rows(&dir, &["app.tcl"])
                .iter()
                .any(|(_, code, _, _)| code == "W308"),
            "{lib}"
        );
    }
    let scratch = Scratch::new("issue2613-abstain");
    // Created in two files: which one a call meets is not knowable.
    scratch.write("a.tcl", "oo::class create Store { method put {k} {} }\n");
    scratch.write("b.tcl", "oo::class create Store { method put {a b} {} }\n");
    scratch.write("twice.tcl", "set s [Store new]\n$s put 1\n$s put 1 2\n");
    assert!(
        rows(&scratch, &["twice.tcl", "a.tcl", "b.tcl"])
            .iter()
            .all(|(file, ..)| file != "twice.tcl")
    );
    scratch.write(
        "lib.tcl",
        "oo::class create Store {\n    method put {k} {}\n    method Hidden {} {}\n}\n",
    );
    scratch.write(
        "ext.tcl",
        "oo::define Store {\n    export Hidden\n    method extra {a b} {}\n}\n",
    );
    scratch.write(
        "use.tcl",
        "source lib.tcl\nsource ext.tcl\nset s [Store new]\n$s Hidden\n$s extra 1 2\n$s extra 1\n",
    );
    assert_eq!(
        rows(&scratch, &["use.tcl"]),
        vec![row("use.tcl", "E002", 6, 1)]
    );
}

/// #2613: a file that loads the class and extends it with `oo::define` adds
/// methods to it. tclsh 8.6.18 / 9.0.4 run `$s extra` and fail `$s nosuch`.
#[test]
fn diag_reads_a_class_extension_written_after_a_source_line() {
    let scratch = Scratch::new("issue2613e");
    scratch.write("lib.tcl", "oo::class create Store { method put {k} {} }\n");
    scratch.write(
        "ext.tcl",
        "source lib.tcl\noo::define Store { method extra {} {} }\n",
    );
    scratch.write(
        "app.tcl",
        "source ext.tcl\nset s [Store new]\n$s put a\n$s extra\n$s nosuch\n",
    );
    scratch.write(
        "both.tcl",
        "source lib.tcl\noo::define Store method extra {} {}\nset s [Store new]\n$s put a\n$s extra\n$s nosuch\n",
    );
    assert_eq!(
        rows(&scratch, &["app.tcl"]),
        vec![row("app.tcl", "W308", 5, 4)]
    );
    assert_eq!(
        rows(&scratch, &["both.tcl"]),
        vec![row("both.tcl", "W308", 6, 4)]
    );
}

/// `local` is a command only in Jim. A sourced file may call the procedure of
/// that name which the file sourcing it defines; tclsh 8.6 runs both calls.
#[test]
fn a_sourced_file_calls_a_procedure_the_dialect_lacks_as_a_command() {
    let scratch = Scratch::new("sourced-disabled");
    scratch.write("app.tcl", "proc local {a} {return $a}\nsource part.tcl\n");
    scratch.write("part.tcl", "local x\nproc h {} {local y}\nlocal x y\n");
    assert_eq!(
        rows(&scratch, &["app.tcl", "part.tcl"]),
        vec![row("part.tcl", "E003", 3, 9)]
    );
    // Without the other file, `local` is still a command this dialect lacks.
    assert_eq!(
        rows(&scratch, &["part.tcl"]),
        vec![
            row("part.tcl", "W002", 1, 1),
            row("part.tcl", "W002", 2, 12),
            row("part.tcl", "W002", 3, 1),
        ]
    );
    // A procedure in a namespace the call does not search is no answer.
    scratch.write(
        "other.tcl",
        "namespace eval n {proc local {a} {return $a}}\n",
    );
    assert_eq!(rows(&scratch, &["other.tcl", "part.tcl"]).len(), 3);
}

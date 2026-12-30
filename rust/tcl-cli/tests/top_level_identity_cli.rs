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

//! #2417: the top-level script and a procedure named `top` are different
//! functions. C Tcl tells them apart structurally (the script compiles with
//! `CompileEnv.procPtr == NULL`, a procedure frame carries `FRAME_IS_PROC`),
//! never by the name `::top`. Every witness here runs a `top` program beside
//! the same program with the procedure renamed, through the built `tcl`
//! binary.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A per-spawn `XDG_CONFIG_HOME` that is never created, so no developer
/// `config.ini` reaches the witnesses.
fn absent_config_home() -> PathBuf {
    static SPAWNS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let spawn = SPAWNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "top-level-identity-cli-config-{}-{spawn}",
        std::process::id()
    ))
}

fn tcl(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tcl"))
        .env("XDG_CONFIG_HOME", absent_config_home())
        .args(args)
        .output()
        .expect("failed to spawn tcl binary")
}

/// Run `tcl`, requiring an exit status in `ok`, and return stdout.
fn run_tcl_ok(args: &[&str], ok: &[i32]) -> String {
    let output = tcl(args);
    assert!(
        output.status.code().is_some_and(|code| ok.contains(&code)),
        "tcl {args:?} exited {:?}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("utf-8 stdout")
}

fn run_tcl(args: &[&str]) -> String {
    run_tcl_ok(args, &[0])
}

/// A fresh scratch directory for one test's files.
fn scratch(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "top-level-identity-cli-{test}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch directory");
    dir
}

fn write(dir: &Path, name: &str, text: &str) -> String {
    let path = dir.join(name);
    std::fs::write(&path, text).expect("write fixture");
    path.to_str().expect("utf-8 path").to_owned()
}

/// `(line, column, code)` for every diagnostic `tcl diag --json` reports,
/// per input file in argument order.
fn diagnostics(inputs: &[&str], dialect: &str) -> Vec<Vec<(u64, u64, String)>> {
    let mut args = vec!["diag", "--json", "--dialect", dialect];
    args.extend_from_slice(inputs);
    // `tcl diag` exits 1 when it reports a warning or an error, 0 otherwise;
    // a panic is 101.
    let output = run_tcl_ok(&args, &[0, 1]);
    let report: serde_json::Value = serde_json::from_str(&output).expect("diag JSON");
    report
        .as_array()
        .expect("a report per input")
        .iter()
        .map(|file| {
            file["diagnostics"]
                .as_array()
                .expect("diagnostics")
                .iter()
                .map(|diagnostic| {
                    (
                        diagnostic["line"].as_u64().expect("a line"),
                        diagnostic["column"].as_u64().expect("a column"),
                        diagnostic["code"].as_str().expect("a code").to_owned(),
                    )
                })
                .collect()
        })
        .collect()
}

fn diagnostics_of_source(source: &str, dialect: &str) -> Vec<(u64, u64, String)> {
    let dir = scratch(&format!("source-{:x}", fxhash(source)));
    let file = write(&dir, "input.tcl", source);
    diagnostics(&[&file], dialect).remove(0)
}

/// Diagnostics without columns: renaming `top` to `top2` moves later columns.
fn lines_and_codes(found: &[(u64, u64, String)]) -> Vec<(u64, String)> {
    found
        .iter()
        .map(|(line, _, code)| (*line, code.clone()))
        .collect()
}

fn fxhash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The issue's program and its controls: every spelling of a procedure
/// called `top`, and the renamed procedure.
const SHAPES: &[&str] = &[
    "set g 1\nproc top {} {}\n",
    "set g 1\nproc ::top {} {}\n",
    "set g 1\nnamespace eval n {proc top {} {}}\n",
    "set g 1\nproc enclosing {} {proc ::top {} {}}\nenclosing\n",
    "set g 1\nproc top {} {}\ntop\n",
    "set g 1\nproc top2 {} {}\n",
];

#[test]
fn diag_explore_and_dataflow_survive_a_proc_named_top() {
    for dialect in ["tcl8.6", "tcl9.0"] {
        for source in SHAPES {
            let found = diagnostics_of_source(source, dialect);
            assert!(
                found.contains(&(1, 5, "W211".to_owned())),
                "{dialect} {source:?}: the script's unused `g` is still reported: {found:?}"
            );
            for view in ["interproc", "sccp", "taint", "dataflow"] {
                let output = run_tcl(&[
                    "explore",
                    "--source",
                    source,
                    "--dialect",
                    dialect,
                    "--show",
                    view,
                    "--text",
                    "--no-colour",
                ]);
                assert!(!output.is_empty(), "{dialect} {view} {source:?}");
            }
            let graph = run_tcl(&[
                "dataflow",
                "--source",
                source,
                "--dialect",
                dialect,
                "--json",
            ]);
            serde_json::from_str::<serde_json::Value>(&graph).expect("dataflow JSON");
        }
    }
}

#[test]
fn a_proc_named_top_reports_exactly_like_a_renamed_one() {
    for (named, renamed) in [
        ("set g 1\nproc top {} {}\n", "set g 1\nproc top2 {} {}\n"),
        (
            "proc top {x} {set y 1; return $x}\nset a [top 1]\n",
            "proc top2 {x} {set y 1; return $x}\nset a [top2 1]\n",
        ),
    ] {
        assert_eq!(
            lines_and_codes(&diagnostics_of_source(named, "tcl8.6")),
            lines_and_codes(&diagnostics_of_source(renamed, "tcl8.6")),
            "{named:?}"
        );
    }
}

#[test]
fn dataflow_keeps_a_proc_named_top_separate_from_the_script() {
    for name in ["top", "top2"] {
        let source = format!("set g 1\nproc {name} {{}} {{}}\n");
        let output = run_tcl(&[
            "dataflow",
            "--source",
            &source,
            "--dialect",
            "tcl8.6",
            "--json",
        ]);
        let graph: serde_json::Value = serde_json::from_str(&output).expect("dataflow JSON");
        let procedures = graph["proc_effects"].as_array().expect("procedure effects");
        assert_eq!(procedures.len(), 1, "{graph}");
        assert_eq!(procedures[0]["name"], format!("::{name}"), "{graph}");
        assert_eq!(procedures[0]["pure"], true, "{graph}");
    }
}

/// The script's `$cmd` dispatch and the procedure's are read from their own
/// frames: Tcl 8.6.18 and 9.0.5 print `A` then `B` for both programs, and a
/// procedure called `top` changes no fact.
#[test]
fn explore_keeps_script_dispatch_facts_separate_from_a_proc_named_top() {
    let callees = |name: &str| {
        let source = format!(
            "proc helper {{x}} {{return $x}}\n\
             proc other {{x}} {{return $x}}\n\
             proc {name} {{}} {{set cmd other; $cmd B}}\n\
             set cmd helper\n\
             $cmd A\n\
             {name}\n"
        );
        let output = run_tcl(&[
            "explore",
            "--source",
            &source,
            "--json",
            "--dialect",
            "tcl8.6",
        ]);
        let report: serde_json::Value = serde_json::from_str(&output).expect("explore JSON");
        report["unitScope"]["callees"]
            .as_array()
            .expect("unit scope callees")
            .clone()
    };
    for name in ["top", "top2"] {
        let callees = callees(name);
        for (callee, argument) in [("::helper", "A"), ("::other", "B")] {
            let row = callees.iter().find(|row| row["name"] == callee);
            assert_eq!(
                row.map(|row| &row["positions"][0]),
                Some(&serde_json::json!({
                    "index": "0",
                    "verdict": format!("uniform literal {argument:?}"),
                })),
                "{name}: {callees:?}"
            );
        }
    }
}

/// A procedure body compiles as a procedure whatever it is called: `catch`
/// in `top` gets the same inline exception range as in `control`.
#[test]
fn dis_compiles_a_proc_named_top_as_a_procedure() {
    let source = "proc top {} {catch {set x A} result; return $result}\n\
                  proc control {} {catch {set x A} result; return $result}\n\
                  puts [list [top] [control]]\n";
    let listing = run_tcl(&["dis", "--source", source, "--dialect", "tcl8.6"]);
    assert_eq!(
        listing.matches("beginCatch4").count(),
        2,
        "both procedures compile `catch` inline:\n{listing}"
    );
}

/// The export names of a WebAssembly binary, read from its export section.
fn wasm_exports(bytes: &[u8]) -> Vec<String> {
    fn leb(bytes: &[u8], at: &mut usize) -> usize {
        let (mut value, mut shift) = (0usize, 0);
        loop {
            let byte = bytes[*at];
            *at += 1;
            value |= usize::from(byte & 0x7f) << shift;
            shift += 7;
            if byte & 0x80 == 0 {
                return value;
            }
        }
    }
    assert_eq!(&bytes[..4], b"\0asm");
    let mut at = 8;
    let mut names = Vec::new();
    while at < bytes.len() {
        let id = bytes[at];
        at += 1;
        let size = leb(bytes, &mut at);
        let end = at + size;
        if id == 7 {
            let mut cursor = at;
            for _ in 0..leb(bytes, &mut cursor) {
                let len = leb(bytes, &mut cursor);
                names.push(String::from_utf8_lossy(&bytes[cursor..cursor + len]).into_owned());
                cursor += len;
                cursor += 1;
                leb(bytes, &mut cursor);
            }
        }
        at = end;
    }
    names
}

/// A valid module never exports one name twice; the host enters through the
/// script's `::top` export.
#[test]
fn compwasm_exports_each_name_once_with_a_proc_named_top() {
    let dir = scratch("compwasm");
    for name in ["top", "top2"] {
        let input = write(
            &dir,
            &format!("{name}.tcl"),
            &format!("proc {name} {{}} {{return A}}\nputs [{name}]\n"),
        );
        let output = dir.join(format!("{name}.wasm"));
        let output = output.to_str().expect("utf-8 path");
        run_tcl(&["compwasm", &input, "--dialect", "tcl8.6", "-o", output]);
        let exports = wasm_exports(&std::fs::read(output).expect("module bytes"));
        let mut unique = exports.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), exports.len(), "{name}: {exports:?}");
        assert!(
            exports.iter().any(|export| export == "::top"),
            "{exports:?}"
        );
    }
}

/// Across files: a library defines `top`; an application sources it, a
/// package index offers it and a package user requires it, each calling it
/// from its own script. Every file reports what the same project reports with
/// the procedure renamed, and a directory input reports what its files do.
#[test]
fn a_library_proc_named_top_beside_scripts_in_other_files() {
    let project = |name: &str| {
        let dir = scratch(&format!("project-{name}"));
        let files = [
            write(
                &dir,
                "lib.tcl",
                &format!("proc {name} {{value}} {{set unused 1; return $value}}\n"),
            ),
            write(
                &dir,
                "app.tcl",
                &format!(
                    "source [file join [file dirname [info script]] lib.tcl]\n\
                     set g 1\n\
                     puts [{name} A]\n"
                ),
            ),
            write(
                &dir,
                "pkgIndex.tcl",
                "package ifneeded toplib 1.0 [list source [file join $dir lib.tcl]]\n",
            ),
            write(
                &dir,
                "user.tcl",
                &format!("package require toplib\nset h 1\nputs [{name} B]\n"),
            ),
        ];
        (dir, files)
    };
    let (dir, files) = project("top");
    let (_, control) = project("top2");
    let inputs: Vec<&str> = files.iter().map(String::as_str).collect();
    let control_inputs: Vec<&str> = control.iter().map(String::as_str).collect();
    let found = diagnostics(&inputs, "tcl8.6");
    let expected = diagnostics(&control_inputs, "tcl8.6");
    assert_eq!(
        found
            .iter()
            .map(|file| lines_and_codes(file))
            .collect::<Vec<_>>(),
        expected
            .iter()
            .map(|file| lines_and_codes(file))
            .collect::<Vec<_>>(),
    );
    assert!(
        found[0].contains(&(1, 23, "W211".to_owned())),
        "the library procedure keeps its own frame: {found:?}"
    );
    let dir_arg = dir.to_str().expect("utf-8 path");
    let mut whole = diagnostics(&[dir_arg], "tcl8.6");
    whole.sort();
    let mut each = found.clone();
    each.sort();
    assert_eq!(whole, each, "a directory input reports what its files do");
    for view in ["interproc", "dataflow"] {
        run_tcl(&[
            "explore",
            inputs[0],
            inputs[1],
            inputs[3],
            "--dialect",
            "tcl8.6",
            "--show",
            view,
            "--text",
            "--no-colour",
        ]);
    }
}

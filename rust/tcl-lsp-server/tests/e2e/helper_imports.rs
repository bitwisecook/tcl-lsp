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
//! Tests whose helper file loads tcltest: `test` and its siblings mean
//! `tcltest::test` in every file that runs the helper, so a test body is a
//! script there.

use std::time::Duration;

use serde_json::Value;

use crate::common::{Lsp, unique_uri};

const HELPER: &str = "package require tcltest\nnamespace import ::tcltest::*\n";
/// As Tcllib's `testsNeedTcltest`: the import runs when the test file calls it.
const PROC_HELPER: &str =
    "proc need v {package require tcltest $v; namespace import -force ::tcltest::*}\n";

fn has(diagnostics: &[Value], code: &str) -> bool {
    diagnostics.iter().any(|d| d["code"] == code)
}

fn basename(uri: &str) -> &str {
    uri.rsplit('/').next().unwrap()
}

fn settled(lsp: &Lsp, uri: &str, until: impl Fn(&[Value]) -> bool) {
    lsp.await_diagnostics_settled(uri, Duration::from_secs(20), until);
}

#[test]
fn a_helper_that_imports_tcltest_makes_test_bodies_scripts() {
    let mut lsp = Lsp::tcl();
    let helper = unique_uri("tcl");
    lsp.open_ready(&helper, HELPER);
    let test = unique_uri("test");
    let body = format!(
        "source {}\ntest a-1 {{}} {{\n    lindex\n}} {{}}\n",
        basename(&helper)
    );
    lsp.open_ready(&test, &body);
    settled(&lsp, &test, |diagnostics| has(diagnostics, "E002"));
    let pulled = lsp.pull_diagnostics(&test);
    assert!(has(&pulled, "E002") && !has(&pulled, "W123"), "{pulled:?}");
    let hover = lsp.hover(&test, 1, 1).to_string();
    assert!(hover.contains("single test case"), "{hover}");

    // Without the import, `test` is unknown and its body is only a word.
    lsp.replace_document(&helper, 2, "package require tcltest\n");
    settled(&lsp, &test, |diagnostics| {
        has(diagnostics, "W123") && !has(diagnostics, "E002")
    });
    let pulled = lsp.pull_diagnostics(&test);
    assert!(!has(&pulled, "E002") && has(&pulled, "W123"), "{pulled:?}");
}

#[test]
fn an_import_in_a_procedure_counts_when_it_is_called() {
    let mut lsp = Lsp::tcl();
    let helper = unique_uri("tcl");
    lsp.open_ready(&helper, PROC_HELPER);
    let source = format!("source {}\n", basename(&helper));
    let body = "test a-1 {} {\n    lindex\n} {}\n";

    let called = unique_uri("test");
    lsp.open_ready(&called, &format!("{source}need 2\n{body}"));
    settled(&lsp, &called, |diagnostics| has(diagnostics, "E002"));

    let uncalled = unique_uri("test");
    lsp.open_ready(&uncalled, &format!("{source}{body}"));
    let own = unique_uri("test");
    lsp.open_ready(
        &own,
        &format!("{source}need 2\nproc test args {{}}\n{body}"),
    );
    for uri in [uncalled, own] {
        let pulled = lsp.pull_diagnostics(&uri);
        assert!(!has(&pulled, "E002"), "{pulled:?}");
    }
}

#[test]
fn a_helper_says_which_constraints_and_match_modes_exist() {
    let mut lsp = Lsp::tcl();
    let helper = unique_uri("tcl");
    let names = "testConstraint local 1\ncustomMatch approx eq\n";
    lsp.open_ready(&helper, &format!("{HELPER}{names}"));
    let test = unique_uri("test");
    let body = format!(
        "source {}\n\
         test a-1 {{}} -constraints local -match approx -body {{list 1}} -result 1\n\
         test a-2 {{}} -constraints locale -match aprox -body {{list 1}} -result 1\n",
        basename(&helper)
    );
    lsp.open_ready(&test, &body);
    let lines = |diagnostics: &[Value], code: &str| -> Vec<u64> {
        (diagnostics.iter())
            .filter(|d| d["code"] == code)
            .filter_map(|d| d["range"]["start"]["line"].as_u64())
            .collect()
    };
    settled(&lsp, &test, |diagnostics| {
        lines(diagnostics, "W155") == [2] && lines(diagnostics, "W157") == [2]
    });
    let pulled = lsp.pull_diagnostics(&test);
    assert_eq!(lines(&pulled, "W155"), [2], "{pulled:?}");
    assert_eq!(lines(&pulled, "W157"), [2], "{pulled:?}");

    // An edit of the helper reaches the test file.
    lsp.replace_document(&helper, 2, HELPER);
    settled(&lsp, &test, |diagnostics| {
        lines(diagnostics, "W155") == [1, 2] && lines(diagnostics, "W157") == [1, 2]
    });
}

/// References and Rename reach a call in the test body of a file that isn't
/// open.
#[test]
fn a_call_in_an_unopened_test_is_found() {
    let root = std::env::temp_dir().join(format!("tcl-lsp-e2e-helper-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let write = |name: &str, text: &str| {
        let path = root.join(name);
        std::fs::write(&path, text).unwrap();
        format!("file://{}", path.to_string_lossy())
    };
    let library = "proc work {} {return 1}\n";
    let uri = write("library.tcl", library);
    write("tools.tcl", HELPER);
    let test = write(
        "work.test",
        "source tools.tcl\nsource library.tcl\ntest w-1 {} -body {\n    work\n} -result 1\n",
    );
    let mut lsp = Lsp::at_workspace_root(&root);
    lsp.open_ready(&uri, library);
    let references = lsp.references(&uri, 0, 6, true);
    let found = references.as_array().unwrap();
    assert!(
        found
            .iter()
            .any(|site| site["uri"] == test.as_str() && site["range"]["start"]["line"] == 3),
        "{references}"
    );
    let edits = lsp.rename(&uri, 0, 6, "labour").to_string();
    assert!(edits.contains("work.test"), "{edits}");
    std::fs::remove_dir_all(&root).unwrap();
}

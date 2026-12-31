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

    // Without the import, the body is only a word. Whether `test` is then
    // unknown (W123) depends on the Tcl library that the machine has.
    lsp.replace_document(&helper, 2, "package require tcltest\n");
    settled(&lsp, &test, |diagnostics| !has(diagnostics, "E002"));
    let pulled = lsp.pull_diagnostics(&test);
    assert!(!has(&pulled, "E002"), "{pulled:?}");

    lsp.replace_document(&helper, 3, HELPER);
    settled(&lsp, &test, |diagnostics| has(diagnostics, "E002"));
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

/// The helper's `package require` may define the commands a test calls; a call
/// outside the tests is still unknown.
#[test]
fn an_unknown_command_in_a_test_body_draws_no_hint() {
    let mut lsp = Lsp::tcl();
    let helper = unique_uri("tcl");
    lsp.open_ready(&helper, HELPER);
    let test = unique_uri("test");
    let body = format!(
        "source {}\nmistyped 1\ntest a-1 {{}} {{\n    matrix m\n    m add\n    lindex\n}} {{}}\n",
        basename(&helper)
    );
    lsp.open_ready(&test, &body);
    settled(&lsp, &test, |diagnostics| has(diagnostics, "E002"));
    let pulled = lsp.pull_diagnostics(&test);
    let lines: Vec<_> = (pulled.iter().filter(|d| d["code"] == "W123"))
        .map(|d| d["range"]["start"]["line"].as_u64())
        .collect();
    assert_eq!(lines, [Some(1)], "{pulled:?}");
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

/// What the files import is kept between requests. An answer from before a
/// change must not stay.
#[test]
fn references_follow_every_change_of_the_helper() {
    const NO_IMPORT: &str = "package require tcltest\n";
    let root = std::env::temp_dir().join(format!("tcl-lsp-e2e-kept-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let uri_of = |name: &str| format!("file://{}", root.join(name).to_string_lossy());
    let library = "proc work {} {return 1}\n";
    let test = "source tools.tcl\nsource library.tcl\ntest w-1 {} -body {\n    work\n}\n";
    std::fs::write(root.join("library.tcl"), library).unwrap();
    std::fs::write(root.join("work.test"), test).unwrap();
    std::fs::write(root.join("tools.tcl"), HELPER).unwrap();
    let (library_uri, helper) = (uri_of("library.tcl"), uri_of("tools.tcl"));

    let mut lsp = Lsp::at_workspace_root(&root);
    lsp.open_ready(&library_uri, library);
    let finds = |references: &Value| references.to_string().contains("work.test");
    let found = |lsp: &mut Lsp| finds(&lsp.references(&library_uri, 0, 6, true));
    // The server learns of a change on disk from a notification.
    let comes_to = |lsp: &mut Lsp, want: bool, after: &str| {
        let end = std::time::Instant::now() + Duration::from_secs(20);
        while found(lsp) != want {
            assert!(std::time::Instant::now() < end, "{after}");
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    assert!(found(&mut lsp) && found(&mut lsp));

    lsp.open_ready(&helper, HELPER);
    assert!(found(&mut lsp));
    for round in 0..3 {
        lsp.replace_document(&helper, 2 * round + 2, NO_IMPORT);
        assert!(!found(&mut lsp), "round {round}");
        lsp.replace_document(&helper, 2 * round + 3, HELPER);
        assert!(found(&mut lsp), "round {round}");
    }

    // A request is on its way when the edit comes.
    let params = serde_json::json!({
        "textDocument": {"uri": library_uri},
        "position": {"line": 0, "character": 6},
        "context": {"includeDeclaration": true},
    });
    let early = lsp.send_request_no_wait("textDocument/references", params);
    lsp.replace_document(&helper, 10, NO_IMPORT);
    assert!(!found(&mut lsp));
    lsp.await_response(early, "textDocument/references", Duration::from_secs(20));
    assert!(!found(&mut lsp));

    // An open test gets its own new records only in its next diagnostics run.
    let test_uri = uri_of("work.test");
    lsp.open_ready(&test_uri, test);
    for round in 0..3 {
        lsp.replace_document(&helper, 2 * round + 11, HELPER);
        assert!(found(&mut lsp), "open, round {round}");
        lsp.replace_document(&helper, 2 * round + 12, NO_IMPORT);
        assert!(!found(&mut lsp), "open, round {round}");
    }
    lsp.close_document(&test_uri);
    comes_to(&mut lsp, false, "the test closed");

    lsp.close_document(&helper);
    comes_to(&mut lsp, true, "closed without saving");

    let changed = |lsp: &mut Lsp, name: &str, kind: u8| {
        lsp.notify(
            "workspace/didChangeWatchedFiles",
            serde_json::json!({"changes": [{"uri": uri_of(name), "type": kind}]}),
        );
    };
    for (text, want) in [(NO_IMPORT, false), (HELPER, true)] {
        std::fs::write(root.join("tools.tcl"), text).unwrap();
        changed(&mut lsp, "tools.tcl", 2);
        comes_to(&mut lsp, want, "changed on disk");
    }
    std::fs::remove_file(root.join("tools.tcl")).unwrap();
    changed(&mut lsp, "tools.tcl", 3);
    comes_to(&mut lsp, false, "deleted");
    std::fs::write(root.join("tools.tcl"), HELPER).unwrap();
    changed(&mut lsp, "tools.tcl", 1);
    comes_to(&mut lsp, true, "added");
    std::fs::remove_dir_all(&root).unwrap();
}

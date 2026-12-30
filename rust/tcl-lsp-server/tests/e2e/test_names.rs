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

//! Test constraints and match modes a suite takes from a helper file it loads
//! with `source`. A constraint of an unrelated file is another one.

use crate::common::helpers::{completion_labels, hover_text, locations, rename_edits};
use crate::common::{Lsp, unique_uri};

const HELPER: &str = "package require tcltest
tcltest::testConstraint net 1
tcltest::customMatch near nearly
";

/// A helper, a suite that loads it, and an unrelated file.
fn suite() -> (Lsp, String, String, String) {
    let mut lsp = Lsp::tcl();
    let [helper, suite, other] = [(); 3].map(|()| unique_uri("tcl"));
    lsp.open_ready(&helper, HELPER);
    let name = helper.rsplit('/').next().expect("a file name");
    lsp.open_ready(
        &suite,
        &format!(
            "package require tcltest\nnamespace import ::tcltest::*\nsource {name}\n\
             test a-1.1 d -constraints {{unix && net}} -match near -body {{set x 1}}\n\
             test a-1.2 d {{-constraints net -body {{set x 1}}}}\n\
             test a-1.3 d -constraints ne\n"
        ),
    );
    lsp.open_ready(&other, "tcltest::testConstraint net 0\n");
    for uri in [&helper, &suite, &other] {
        lsp.await_diagnostics(uri);
    }
    (lsp, helper, suite, other)
}

#[test]
fn a_constraint_is_found_in_the_file_that_defines_it() {
    let (mut lsp, helper, suite, _) = suite();
    let found = locations(&lsp.definition(&suite, 3, 36));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].uri, helper);
    assert_eq!(found[0].range["start"]["line"], 1);
    let mode = locations(&lsp.definition(&suite, 3, 49));
    assert_eq!(mode[0].range["start"]["line"], 2);

    let mut uses: Vec<_> = locations(&lsp.references(&helper, 1, 25, true))
        .iter()
        .map(|loc| (loc.uri.clone(), loc.range["start"]["line"].as_u64()))
        .collect();
    uses.sort();
    let mut expected = vec![
        (helper.clone(), Some(1)),
        (suite.clone(), Some(3)),
        (suite.clone(), Some(4)),
    ];
    expected.sort();
    assert_eq!(uses, expected);

    let hover = hover_text(&lsp.hover(&suite, 3, 36));
    let name = helper.rsplit('/').next().expect("a file name");
    assert!(hover.contains(&format!("Defined in `{name}`")), "{hover}");
}

#[test]
fn a_helper_loaded_in_two_namespaces_defines_a_constraint_once() {
    let (mut lsp, helper, suite, _) = suite();
    let name = helper.rsplit('/').next().expect("a file name");
    let second = unique_uri("tcl");
    lsp.open_ready(
        &second,
        &format!("namespace eval suite {{\n    source {name}\n}}\n"),
    );
    lsp.await_diagnostics(&second);
    assert_eq!(locations(&lsp.definition(&suite, 3, 36)).len(), 1);
    assert_eq!(locations(&lsp.references(&suite, 3, 36, true)).len(), 3);
}

#[test]
fn a_rename_reaches_the_linked_files_only() {
    let (mut lsp, helper, suite, other) = suite();
    for (uri, line, column) in [(&helper, 1, 25), (&suite, 3, 36)] {
        let edits = rename_edits(&lsp.rename(uri, line, column, "network.up"));
        assert_eq!(edits.get(&helper).map(Vec::len), Some(1));
        assert_eq!(edits.get(&suite).map(Vec::len), Some(2));
        assert!(!edits.contains_key(&other));
    }
    // A name with a `-` is fine for a test, not for a constraint.
    let edits = rename_edits(&lsp.rename(&suite, 3, 6, "io-2.1"));
    assert_eq!(edits.get(&suite).map(Vec::len), Some(1));
    let error = lsp.rename_error(&suite, 3, 36, "io-2.1");
    let message = error["message"].as_str().unwrap_or_default();
    assert!(message.contains("can only have"), "{error}");
}

#[test]
fn a_rename_to_a_taken_name_says_where_that_name_is() {
    let mut lsp = Lsp::tcl();
    let [helper, suite] = [(); 2].map(|()| unique_uri("tcl"));
    lsp.open_ready(
        &helper,
        "package require tcltest\n\ntcltest::testConstraint net 1\n",
    );
    let name = helper.rsplit('/').next().expect("a file name");
    let suite_name = suite.rsplit('/').next().expect("a file name");
    lsp.open_ready(
        &suite,
        &format!(
            "package require tcltest\nsource {name}\n\
             tcltest::testConstraint disk 1\ntcltest::testConstraint slow 1\n"
        ),
    );
    for uri in [&helper, &suite] {
        lsp.await_diagnostics(uri);
    }
    for (new_name, place) in [
        ("net", format!("({name}, line 3)")),
        ("slow", format!("({suite_name}, line 4)")),
    ] {
        let error = lsp.rename_error(&suite, 2, 25, new_name);
        let message = error["message"].as_str().unwrap_or_default();
        assert!(message.contains(&place), "{error}");
    }
}

#[test]
fn completion_offers_what_the_helper_defines() {
    let (mut lsp, _, suite, _) = suite();
    let labels = completion_labels(&lsp.completion(&suite, 5, 28));
    assert_eq!(labels, ["net"]);
}

#[test]
fn a_rename_names_the_file_it_would_leave_behind() {
    let (mut lsp, helper, suite, _) = suite();
    let runner = unique_uri("tcl");
    lsp.open_ready(
        &runner,
        "package require tcltest\ntcltest::configure -constraints net -skip a-1.1\n\
         tcltest::runAllTests\n",
    );
    lsp.await_diagnostics(&runner);
    for (uri, line, column, new_name) in [
        (&helper, 1, 25, "network"),
        (&suite, 3, 36, "network"),
        (&suite, 3, 6, "a-2.1"),
    ] {
        let error = lsp.rename_error(uri, line, column, new_name);
        let message = error["message"].as_str().unwrap_or_default();
        assert!(message.contains("line 2 may name"), "{error}");
        assert!(message.contains(&runner), "{error}");
    }
    let edits = rename_edits(&lsp.rename(&suite, 4, 6, "a-2.2"));
    assert_eq!(edits.get(&suite).map(Vec::len), Some(1));

    let lost = unique_uri("tcl");
    lsp.open_ready(
        &lost,
        "package require tcltest\nsource $helper\n\
         tcltest::test b-1 d -match near -body {}\n",
    );
    lsp.await_diagnostics(&lost);
    let error = lsp.rename_error(&helper, 2, 22, "close");
    let message = error["message"].as_str().unwrap_or_default();
    assert!(
        message.contains("not known where that file gets it from"),
        "{error}"
    );
    assert!(message.contains(&lost), "{error}");
}

/// The main file loads tcltest and imports its commands, so the files it runs
/// use them by their short names. No diagnostics are awaited: a rename has to
/// wait for the files itself.
#[test]
fn a_file_gets_the_commands_that_the_file_loading_it_imports() {
    let mut lsp = Lsp::tcl();
    let [helper, suite, main] = [(); 3].map(|()| unique_uri("tcl"));
    let [helper_name, suite_name] =
        [&helper, &suite].map(|uri| uri.rsplit('/').next().expect("a file name"));
    lsp.open_ready(
        &helper,
        "testConstraint net 1\nproc mk {} {return 1}\nproc web {} {}\n",
    );
    lsp.open_ready(
        &suite,
        "test a-1 d -constraints net -body {mk; testConstraint net} -result 1\n\
         test a-2 d -constraints {[mk]} -body {web}\n",
    );
    lsp.open_ready(
        &main,
        &format!(
            "package require tcltest\nnamespace import ::tcltest::*\n\
             source {helper_name}\nsource {suite_name}\n"
        ),
    );
    for (line, column, new_name, in_suite) in
        [(0, 16, "network", 2), (1, 6, "make", 2), (2, 6, "netto", 1)]
    {
        let edits = rename_edits(&lsp.rename(&helper, line, column, new_name));
        assert_eq!(edits.get(&helper).map(Vec::len), Some(1), "{new_name}");
        assert_eq!(
            edits.get(&suite).map(Vec::len),
            Some(in_suite),
            "{new_name}"
        );
        assert!(!edits.contains_key(&main), "{new_name}");
    }
}

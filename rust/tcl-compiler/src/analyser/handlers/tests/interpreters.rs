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

//! `interp create` and the isolation of scripts evaluated in a child interpreter.

use super::*;

#[test]
fn interp_create_value_words_unchanged_for_bare_and_flagged_forms_issue_1025() {
    // TN — the shapes that already worked must be byte-for-byte
    // unchanged by the switch to list parsing.
    assert_eq!(
        elements("[interp create -safe -- name]"),
        Some(vec![
            "interp".into(),
            "create".into(),
            "-safe".into(),
            "--".into(),
            "name".into()
        ])
    );
    assert_eq!(
        elements("[interp create]"),
        Some(vec!["interp".into(), "create".into()])
    );
    // Only one whole bracketed substitution is a call.
    assert_eq!(elements("interp create child"), None);
}

// `interp create` — the registry's `InterpreterTransition::Create`,
// whose option scan mirrors tclInterp.c (`create_reads_the_c_option_scan`
// in `tcl-registry`'s `interp.rs` pins every row against tclsh 8.4–9.1).

/// Analyse `interp create WORDS…` under Tcl 8.6 and report whether `path`
/// was recorded, and as safe.
fn created_by(words: &[&str], path: &str) -> Option<bool> {
    let a = analysed(&format!("interp create {}\n", words.join(" ")));
    let key = a.qualified_interp_key(path);
    a.interpreters.get(&key).map(|state| state.safe)
}

#[test]
fn interp_create_flags_are_still_scanned_after_the_path() {
    // C Tcl examines every word and treats a `-` word as a flag until
    // `--`, whether or not the path has been read. tclsh8.6/9.0:
    // `interp create x -safe` yields `interp issafe x` == 1. Stopping at
    // the path recorded `x` as an *unsafe* interpreter.
    assert_eq!(created_by(&["x", "-safe"], "x"), Some(true));
    assert_eq!(created_by(&["-safe", "y"], "y"), Some(true));
    // `-safe` matches by unique prefix.
    assert_eq!(created_by(&["-s", "x"], "x"), Some(true));
}

#[test]
fn interp_create_double_dash_ends_flag_parsing() {
    // tclsh8.6/9.0: `interp create -safe -- z` creates a safe `z`, and
    // `interp create -- -safe` creates an *unsafe* interpreter whose
    // path is the literal `-safe`.
    assert_eq!(created_by(&["-safe", "--", "z"], "z"), Some(true));
    assert_eq!(created_by(&["--", "-safe"], "-safe"), Some(false));
}

#[test]
fn interp_create_two_path_words_record_no_path() {
    // tclsh8.6/9.0: `interp create a b` is `wrong # args`, and `interp
    // create n -bogus` a bad option. No interpreter is created, so
    // recording either word would bind a name that does not exist.
    assert_eq!(created_by(&["a", "b"], "a"), None);
    assert_eq!(created_by(&["a", "b"], "b"), None);
    assert_eq!(created_by(&["n", "-bogus"], "n"), None);
    assert_eq!(
        created_by(&["--", "x", "-safe"], "x"),
        None,
        "after `--` a second `-` word is a path word, so this is the error shape too",
    );
}

#[test]
fn interp_create_bare_and_flag_only_forms_are_unchanged() {
    // TN control: a named child is recorded; an auto-named one has no
    // name this file can reference, so nothing is.
    assert_eq!(created_by(&["child"], "child"), Some(false));
    let a = analysed("interp create -safe\n");
    assert!(a.interpreters.is_empty());
    // A computed path makes interpreter existence unknowable.
    let a = analysed("set name [gets stdin]\ninterp create $name\n");
    assert!(a.interpreters.is_empty());
    assert!(a.dynamic_interp_ops);
}

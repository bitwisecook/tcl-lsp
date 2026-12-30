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

//! Command rename in a program where one call cannot be followed: the edit
//! covers every place that names the command, or there is no edit.

use crate::common::helpers::{completion_labels, rename_edits};
use crate::common::{Lsp, ScratchDir, unique_uri};
use crate::tcloo_class_references::apply_edits;

/// `$callback` may run anything, so nothing after it is proved.
const UNKNOWN_CALL: &str = "proc run {callback} { uplevel #0 $callback }\nrun $argv\n";

/// The program after the rename, or `None` when the server refuses it.
fn renamed(source: &str, line: u32, character: u32, new_name: &str) -> Option<String> {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, source);
    if !lsp.rename_error(&uri, line, character, new_name).is_null() {
        return None;
    }
    let edits = rename_edits(&lsp.rename(&uri, line, character, new_name));
    Some(apply_edits(source, &edits, &uri))
}

#[test]
fn rename_covers_every_call_beside_an_unknown_one() {
    let source = format!("proc work {{}} {{ return 1 }}\n{UNKNOWN_CALL}puts [work]\n");
    assert_eq!(
        renamed(&source, 0, 6, "job"),
        Some(source.replace("work", "job"))
    );
}

#[test]
fn rename_edits_every_mention_or_none() {
    for tail in [
        "after idle {eval work}\n",
        "set table {name work}\n",
        "namespace eval tool { namespace export work; namespace ensemble create }\n",
    ] {
        let source = format!("proc work {{}} {{ return 1 }}\n{UNKNOWN_CALL}puts [work]\n{tail}");
        let result = renamed(&source, 0, 6, "job");
        assert!(
            result.is_none() || result.as_deref() == Some(&source.replace("work", "job")),
            "{tail:?}: {result:?}"
        );
    }
}

/// `[wor\u006b]` calls `work`: tclsh 8.6 and 9.0 print 1 for it.
#[test]
fn rename_never_leaves_an_escaped_spelling_behind() {
    let escaped = "puts [wor\\u006b]\n";
    for calls in [
        format!("{UNKNOWN_CALL}puts [work]\n{escaped}"),
        format!("{escaped}puts [work]\n{UNKNOWN_CALL}"),
        format!("{escaped}puts [work]\n"),
    ] {
        let source = format!("proc work {{}} {{ return 1 }}\n{calls}");
        let result = renamed(&source, 0, 6, "job");
        assert!(
            result
                .as_deref()
                .is_none_or(|after| !after.contains("wor\\u006b")),
            "{calls}: {result:?}"
        );
    }
}

#[test]
fn rename_is_refused_when_the_new_name_leaves_the_ensembles_export_glob() {
    let source = format!(
        "namespace eval tool {{\n    proc work {{}} {{ return 1 }}\n    namespace export wo*\n    namespace ensemble create\n}}\n{UNKNOWN_CALL}puts [tool work]\n"
    );
    assert_eq!(renamed(&source, 1, 10, "job"), None);
}

/// tclsh allows `work` in a comment and a variable of the same name to stay.
#[test]
fn rename_leaves_comments_and_variables_alone() {
    let source = format!("# work\nproc work {{}} {{ return 1 }}\n{UNKNOWN_CALL}puts [work]\n");
    let expected = source
        .replace("proc work", "proc job")
        .replace("[work]", "[job]");
    assert_eq!(renamed(&source, 1, 6, "job"), Some(expected));
}

/// A workspace on disk holding `files`.
fn workspace(tag: &str, files: &[(&str, &str)]) -> ScratchDir {
    let root = ScratchDir::at(
        std::env::temp_dir().join(format!("tcl-lsp-e2e-rename-{tag}-{}", std::process::id())),
    );
    std::fs::create_dir_all(&root).expect("mk workspace root");
    for (name, text) in files {
        std::fs::write(root.join(name), text).expect("write fixture");
    }
    root
}

/// The scan that first finds a metaclass changes what later files are read
/// with. It used to leave the index marked incomplete, and every rename of the
/// session refused.
#[test]
fn rename_works_in_a_workspace_that_declares_a_metaclass() {
    let source = format!("proc work {{}} {{ return 1 }}\n{UNKNOWN_CALL}puts [work]\n");
    let root = workspace(
        "metaclass",
        &[
            (
                "meta.tcl",
                "oo::class create Meta { superclass oo::class }\n",
            ),
            (
                "shape.tcl",
                "Meta create Shape { method area {} { return 0 } }\n",
            ),
            ("main.tcl", &source),
        ],
    );
    let mut lsp = Lsp::with_config_at_root(serde_json::json!({}), &root);
    let uri = tcl_lsp_server::canonical_file_uri(root.join("main.tcl"))
        .expect("a file URI")
        .to_string();
    lsp.open_ready(&uri, &source);
    let edits = rename_edits(&lsp.rename(&uri, 0, 6, "job"));
    assert_eq!(
        apply_edits(&source, &edits, &uri),
        source.replace("work", "job")
    );
}

/// A file the scan left out may use the name.
#[test]
fn rename_says_when_the_scan_left_files_out() {
    let source = format!("proc work {{}} {{ return 1 }}\n{UNKNOWN_CALL}puts [work]\n");
    let root = workspace(
        "capped",
        &[
            ("main.tcl", &source),
            ("a.tcl", "work\n"),
            ("b.tcl", "work\n"),
        ],
    );
    let config = serde_json::json!({ "workspaceScan": { "maxFiles": 1 } });
    let mut lsp = Lsp::with_config_at_root(config, &root);
    let uri = tcl_lsp_server::canonical_file_uri(root.join("main.tcl"))
        .expect("a file URI")
        .to_string();
    lsp.open_ready(&uri, &source);
    let refusal = lsp.rename_error(&uri, 0, 6, "job").to_string();
    assert!(refusal.contains("workspaceScan.maxFiles"), "{refusal}");
}

/// A definition written with a leading `::` inside `namespace eval` makes a
/// global command, and keeps its `::` when renamed. The renamed file prints
/// what the original does on tclsh 8.6.18, 9.0.5 and 9.1.0 (#3511).
#[test]
fn a_global_definition_inside_a_namespace_keeps_its_colons_3511() {
    for (source, line, column) in [
        (
            "namespace eval n {\n    proc ::old {} {return global}\n    proc u {} {::old}\n}\nputs [::old][n::u]\n",
            1,
            12,
        ),
        (
            "namespace eval n {\n    oo::class create ::old {method m {} {return m}}\n    proc u {} {[::old new] m}\n}\nputs [[old new] m][n::u]\n",
            1,
            24,
        ),
    ] {
        for directive in ["", "# tcl-dialect: tcl9.0\n"] {
            let source = format!("{directive}{source}");
            let line = line + u32::from(!directive.is_empty());
            assert_eq!(
                renamed(&source, line, column, "fresh"),
                Some(source.replace("old", "fresh"))
            );
        }
    }
}

/// #3606: a variable that is the command word is an ordinary use of it. tclsh
/// stops at `$o a` when the rename leaves one behind.
#[test]
fn rename_and_references_reach_a_variable_as_the_command_word_3606() {
    let source = "proc p {o} {\n    $o a\n    puts $o\n    [$o b] c\n    set x [$o d]\n    \
        $o e $o\n    {*}$o f\n    list $o g\n}\n";
    assert_eq!(
        renamed(source, 0, 8, "fresh"),
        Some(source.replace("$o", "$fresh").replace("{o}", "{fresh}"))
    );
    let command = "set c lindex\nputs [$c {a b} 0]\n";
    assert_eq!(
        renamed(command, 0, 4, "take"),
        Some("set take lindex\nputs [$take {a b} 0]\n".to_owned())
    );
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, source);
    for (line, character) in [(0, 8), (1, 5), (6, 8)] {
        let found = lsp.references(&uri, line, character, true);
        assert_eq!(found.as_array().map(Vec::len), Some(9), "{line}: {found}");
    }
}

/// #3601: tcltest splits one word that holds every option, so a script in it
/// runs like one written as a word of its own.
#[test]
fn rename_edits_calls_in_a_test_with_its_options_in_one_word_3601() {
    let source = "package require tcltest\nnamespace import ::tcltest::*\n\
        proc helper {x} {return $x}\ntest a-1 {} {\n    -setup {helper 0}\n    \
        -body {helper 1}\n    -result 1\n}\n";
    assert_eq!(
        renamed(source, 2, 6, "worker"),
        Some(source.replace("helper", "worker"))
    );
}

/// #3600: `test` and `customMatch` answer alike by their imported and their
/// qualified names.
#[test]
fn issue3600_an_imported_tcltest_command_answers_as_the_qualified_one() {
    let source = "package require tcltest\nnamespace import ::tcltest::*\n\
        proc near {e a} {return 1}\ncustomMatch close near\ntest a-1 {} -bo\n\
        ::tcltest::test a-2 {} -bo\n\
        customMatch same {apply {{e a} {string equal $e $a}}}\n";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diagnostics = lsp.open_ready(&uri, source);
    assert!(
        diagnostics.iter().all(|found| found["code"] != "W210"),
        "{diagnostics:?}"
    );
    for (line, column) in [(4, 14), (5, 25)] {
        assert_eq!(
            completion_labels(&lsp.completion(&uri, line, column)),
            ["-body"],
            "line {line}"
        );
    }
    let help = lsp.signature_help(&uri, 3, 18);
    assert!(
        help["signatures"][0]["label"]
            .as_str()
            .is_some_and(|label| label.contains("customMatch")),
        "{help}"
    );
    assert_eq!(
        renamed(source, 2, 5, "close_to"),
        Some(source.replace("near", "close_to"))
    );
}

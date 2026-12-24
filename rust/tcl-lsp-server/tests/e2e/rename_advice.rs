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

use crate::common::helpers::rename_edits;
use crate::common::{Lsp, unique_uri};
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

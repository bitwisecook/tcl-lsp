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

//! What a method call reaches when its receiver is made or named in an unusual
//! way: the audit cases of #2994 and #3007. Each program was run in tclsh 8.6
//! before and after the rename.

use crate::common::helpers::{apply_all_edits, rename_edits};
use crate::common::{Lsp, unique_uri};

/// The files after renaming the word at `|` in one of `marked`, and
/// whether the editor was offered that rename.
pub(crate) fn renamed(marked: &[&str], new: &str) -> (bool, Vec<String>) {
    renamed_in(Lsp::tcl(), marked, new)
}

/// [`renamed`] in the server `lsp`. A refusal leaves every file as it was.
pub(crate) fn renamed_in(mut lsp: Lsp, marked: &[&str], new: &str) -> (bool, Vec<String>) {
    let (file, at) = (marked.iter().enumerate())
        .find_map(|(file, text)| Some((file, text.find('|')?)))
        .expect("cursor");
    let line = marked[file][..at].matches('\n').count();
    let column = at - marked[file][..at].rfind('\n').map_or(0, |end| end + 1);
    let (line, column) = (u32::try_from(line).unwrap(), u32::try_from(column).unwrap());
    let texts: Vec<String> = marked.iter().map(|text| text.replace('|', "")).collect();
    let uris: Vec<String> = texts.iter().map(|_| unique_uri("tcl")).collect();
    for (uri, text) in uris.iter().zip(&texts).rev() {
        lsp.open_ready(uri, text);
    }
    let offered = lsp.prepare_rename_response(&uris[file], line, column)["result"].is_object();
    let edits = if lsp.rename_error(&uris[file], line, column, new).is_null() {
        rename_edits(&lsp.rename(&uris[file], line, column, new))
    } else {
        std::collections::BTreeMap::new()
    };
    let after = uris
        .iter()
        .zip(&texts)
        .map(|(uri, text)| {
            edits
                .get(uri)
                .map_or_else(|| text.clone(), |edits| apply_all_edits(edits, text))
        })
        .collect();
    (offered, after)
}

const BASE_AND_KID: &str =
    "oo::class create Base {method greet {} {return b}}\noo::class create Kid {superclass Base}\n";

#[test]
fn a_method_rename_reaches_every_receiver_of_its_objects_2994() {
    for (files, new) in [
        // A new object as the receiver.
        (
            &[
                "oo::class create Kid {method gre|et {} {return k}}\nputs [[Kid new] greet]\nset k [Kid new]\nputs [$k greet]\n",
            ][..],
            "hail",
        ),
        // Objects named by a literal list.
        (
            &[
                "foreach n {a b c} {\n    oo::object create $n\n    oo::objdefine $n {method gre|et {} {return hi}}\n}\nputs [a greet][b greet][c greet]\n",
            ],
            "hail",
        ),
        // An inherited method, called where the class is declared and in a
        // file that only uses it.
        (
            &[
                "oo::class create Base {method greet {} {return b}}\noo::class create Kid {superclass Base}\nset v [Kid new]\nputs [$v gre|et]\n",
            ],
            "hail",
        ),
        (
            &["set v [Kid new]\nputs [$v gre|et]\n", BASE_AND_KID],
            "hail",
        ),
        (
            &[
                "set q [foo bar]\nset v [Kid new]\nputs [$v gre|et]\n",
                BASE_AND_KID,
            ],
            "hail",
        ),
        // The analysis follows nothing after `puts [info script]`.
        (
            &[
                "puts [info script]\nset v [Kid new]\nputs [$v gre|et]\n",
                BASE_AND_KID,
            ],
            "hail",
        ),
    ] {
        let (offered, after) = renamed(files, new);
        let expected: Vec<String> = files
            .iter()
            .map(|text| text.replace('|', "").replace("greet", new))
            .collect();
        assert_eq!(after, expected);
        assert!(offered, "{files:?}");
    }
}

/// `Kid` inside `namespace eval other` is another file's `::other::Kid`.
#[test]
fn a_class_object_method_rename_leaves_a_shadowing_class_alone_2994() {
    let files = [
        "oo::class create Kid {\n    self method ma|ke {} {return k}\n}\nputs [Kid make]\nnamespace eval other {\n    puts [Kid make]\n}\n",
        "namespace eval other {}\noo::class create ::other::Kid {\n    self method make {} {return o}\n}\n",
    ];
    let (offered, after) = renamed(&files, "build");
    assert_eq!(
        after[0],
        "oo::class create Kid {\n    self method build {} {return k}\n}\nputs [Kid build]\nnamespace eval other {\n    puts [Kid make]\n}\n"
    );
    assert_eq!(after[1], files[1]);
    assert!(offered);
}

/// The class object answers `new` itself, so `$k` is no `Kid` (#3007). Where a
/// mixin of the class object answers it, the rename may refuse instead.
#[test]
fn an_object_from_a_replaced_new_is_not_of_that_class_3007() {
    let program = |class_side: &str| {
        format!(
            "oo::class create Actual {{method greet {{}} {{return a}}}}\noo::class create M {{method new {{}} {{return [Actual new]}}}}\noo::class create Kid {{\n    {class_side}\n    method gre|et {{}} {{return k}}\n}}\nset k [Kid new]\nputs [$k greet]\n"
        )
    };
    let replaced = program("self method new {} {return [Actual new]}");
    let (_, after) = renamed(&[&replaced], "hail");
    assert!(after[0].ends_with("puts [$k greet]\n"), "{}", after[0]);

    let mixed = program("self mixin M").replace('|', "");
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, &mixed);
    let error = lsp.rename_error(&uri, 4, 13, "hail");
    let message = error["message"].as_str().unwrap_or_default();
    assert!(
        message.contains("receiver whose class is not tracked"),
        "{error}"
    );
}

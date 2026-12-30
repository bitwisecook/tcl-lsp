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
//! A file that a `source` in a namespace runs there: `proc helper` of `b.tcl`
//! is `::x::helper`. Each program was run in tclsh 8.6 and 9.0 before and
//! after the rename.

use serde_json::json;

use crate::common::helpers::{apply_all_edits, rename_edits};
use crate::common::{Lsp, unique_uri};

const LIBRARY: &str = "proc helper {} {return b}\nhelper\n";

/// Where `needle` starts in `text`.
fn place(text: &str, needle: &str) -> (u32, u32) {
    let at = text.find(needle).expect("needle");
    let line = text[..at].matches('\n').count();
    let column = at - text[..at].rfind('\n').map_or(0, |end| end + 1);
    (u32::try_from(line).unwrap(), u32::try_from(column).unwrap())
}

/// A program of files in one directory, the last one opened first.
struct Program {
    lsp: Lsp,
    files: Vec<(String, String)>,
}

impl Program {
    fn open(files: &[(&str, &str)]) -> Self {
        let mut lsp = Lsp::with_config(json!({ "dialect": "tcl8.6" }));
        let directory = unique_uri("tcl").trim_end_matches(".tcl").to_owned();
        let files: Vec<_> = files
            .iter()
            .map(|(name, text)| (format!("{directory}/{name}"), (*text).to_owned()))
            .collect();
        for (uri, text) in files.iter().rev() {
            lsp.open_ready(uri, text);
        }
        Self { lsp, files }
    }

    /// The files after a rename from `needle` in the file of that index.
    fn renamed(&mut self, file: usize, needle: &str, new: &str) -> Vec<String> {
        let (uri, text) = &self.files[file];
        let (line, column) = place(text, needle);
        let edits = rename_edits(&self.lsp.rename(uri, line, column, new));
        self.files
            .iter()
            .map(|(uri, text)| {
                edits
                    .get(uri)
                    .map_or_else(|| text.clone(), |edits| apply_all_edits(edits, text))
            })
            .collect()
    }
}

const CALLERS: [&str; 4] = [
    "namespace eval ::x {source [file join [file dirname [info script]] b.tcl]}\n::x::helper\n",
    "namespace eval ::x {\n    variable here [file dirname [info script]]\n    source $here/b.tcl\n}\n::x::helper\n",
    "namespace eval ::x {\n    source [file dirname [info script]]/c.tcl\n    source [file dirname [info script]]/b.tcl\n}\n::x::helper\n",
    "namespace eval ::x {\n    source [file dirname [info script]]/c.tcl\n    source [file dirname [info script]]/b.tcl\n    proc run {} {helper}\n}\n::x::run\n",
];

#[test]
fn a_rename_reaches_the_calls_by_the_name_the_namespace_gives() {
    for caller in CALLERS {
        let files = [
            ("a.tcl", caller),
            ("b.tcl", LIBRARY),
            ("c.tcl", "set c 1\n"),
        ];
        let expected = files.map(|(_, text)| text.replace("helper", "assist"));
        assert_eq!(
            Program::open(&files).renamed(1, "helper", "assist"),
            expected,
            "from the declaration: {caller}"
        );
        assert_eq!(
            Program::open(&files).renamed(0, "helper", "assist"),
            expected,
            "from the call: {caller}"
        );
    }
}

#[test]
fn definition_and_references_follow_a_computed_source_path() {
    for caller in CALLERS {
        let files = [
            ("a.tcl", caller),
            ("b.tcl", LIBRARY),
            ("c.tcl", "set c 1\n"),
        ];
        let mut program = Program::open(&files);
        let (uri, library) = (program.files[0].0.clone(), program.files[1].0.clone());
        let (line, column) = place(caller, "helper");
        let found = program.lsp.definition(&uri, line, column);
        let found = found.as_array().expect("locations");
        assert_eq!(found.len(), 1, "{caller}: {found:?}");
        assert_eq!(found[0]["uri"], library.as_str(), "{caller}");
        assert_eq!(found[0]["range"]["start"]["line"], 0, "{caller}");
        for (from, at) in [(&uri, (line, column)), (&library, (0, 5))] {
            let sites = program.lsp.references(from, at.0, at.1, true);
            let count = |file: &str| {
                let sites = sites.as_array().expect("locations");
                sites.iter().filter(|site| site["uri"] == file).count()
            };
            assert_eq!((count(&uri), count(&library)), (1, 2), "{caller}: {sites}");
        }
    }
}

/// The call cannot take a name that another command of the namespace has.
#[test]
fn a_rename_that_would_take_another_commands_name_is_refused() {
    let caller = format!("{}proc ::x::assist {{}} {{}}\n", CALLERS[0]);
    let files = [("a.tcl", caller.as_str()), ("b.tcl", LIBRARY)];
    let mut program = Program::open(&files);
    let library = program.files[1].0.clone();
    assert!(!program.lsp.rename_error(&library, 0, 5, "assist").is_null());
}

/// tclsh 8.6 and 9.0: `c.tcl` runs in `::x::inner`, as `inner` starts from the
/// namespace that `b.tcl` runs in, and nothing makes `::inner::helper`.
#[test]
fn a_nested_relative_namespace_starts_where_its_file_is_sourced() {
    let files = [
        (
            "a.tcl",
            "namespace eval ::x {\n    source [file dirname [info script]]/d.tcl\n    source [file dirname [info script]]/b.tcl\n}\n::x::inner::helper\n",
        ),
        (
            "b.tcl",
            "namespace eval inner {source [file dirname [info script]]/c.tcl}\n",
        ),
        ("c.tcl", LIBRARY),
        ("d.tcl", "set d 1\n"),
        ("other.tcl", "catch {::inner::helper}\n"),
    ];
    let mut expected = files.map(|(_, text)| text.replace("helper", "assist"));
    expected[4] = files[4].1.to_owned();
    assert_eq!(
        Program::open(&files).renamed(2, "helper", "assist"),
        expected
    );
}

/// The later file's `helper` replaces the earlier one's, so a rename of either
/// cannot tell which of them a call elsewhere reaches.
#[test]
fn a_name_that_two_sourced_files_declare_is_not_guessed() {
    let files = [
        (
            "a.tcl",
            "namespace eval ::x {\n    source [file dirname [info script]]/b.tcl\n    source [file dirname [info script]]/c.tcl\n}\n::x::helper\n",
        ),
        ("b.tcl", LIBRARY),
        ("c.tcl", LIBRARY),
    ];
    let mut program = Program::open(&files);
    let uris: Vec<_> = program.files.iter().map(|(uri, _)| uri.clone()).collect();
    let found = program.lsp.definition(&uris[0], 4, 6);
    let first = found[0]["uri"].as_str();
    assert!(first.is_none() || first == Some(&uris[2]), "{found}");
    for library in &uris[1..] {
        let error = program.lsp.rename_error(library, 0, 5, "assist");
        assert!(!error.is_null(), "{library}");
        let sites = program.lsp.references(library, 0, 5, true);
        let sites = sites.as_array().expect("locations");
        assert!(sites.iter().all(|site| site["uri"] != uris[0].as_str()));
    }
}

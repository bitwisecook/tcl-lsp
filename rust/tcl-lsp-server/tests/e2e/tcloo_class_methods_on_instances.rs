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
//! A Tcl 9 `classmethod` also answers instances: `C make`, `$c make` and
//! `my make` run the same body, unless a later `method make` of the class or a
//! `method make` of a subclass takes the name. Each program was run in tclsh
//! 9.0 before and after the rename.

use crate::common::Lsp;
use crate::issue2994_receivers::renamed_in;

/// Renames the class method or method at each `|` in turn. Every place it must
/// edit is written `^make`.
fn assert_renamed_from_everywhere(files: &[&str]) {
    let expected: Vec<String> = files
        .iter()
        .map(|text| text.replace("^make", "build"))
        .collect();
    let sites: Vec<(usize, usize)> = files
        .iter()
        .enumerate()
        .flat_map(|(file, text)| text.match_indices('^').map(move |(at, _)| (file, at)))
        .collect();
    for (file, at) in sites {
        let marked: Vec<String> = files
            .iter()
            .enumerate()
            .map(|(index, text)| {
                if index == file {
                    format!("{}|{}", &text[..at], &text[at + 1..]).replace('^', "")
                } else {
                    text.replace('^', "")
                }
            })
            .collect();
        let marked: Vec<&str> = marked.iter().map(String::as_str).collect();
        assert_eq!(
            renamed_in(Lsp::tcl9(), &marked, "build"),
            (true, expected.clone()),
            "from {file}:{at}"
        );
    }
}

#[test]
fn a_rename_of_a_class_method_reaches_the_calls_on_instances() {
    for program in [
        "oo::class create F {\n    classmethod ^make {} {return obj}\n    method run {} {my ^make}\n}\nset f [F new]\nputs [$f ^make][$f run][F ^make]\n",
        "oo::class create B {\n    classmethod ^make {} {return obj}\n}\noo::class create S {\n    superclass B\n}\nset s [S new]\nputs [$s ^make][S ^make][B ^make]\n",
        // The class method takes the place of an earlier method.
        "oo::class create F {\n    method make {} {return 1}\n    classmethod ^make {} {return obj}\n}\nset f [F new]\nputs [$f ^make][F ^make]\n",
        // A later method takes the name on instances only.
        "oo::class create F {\n    classmethod ^make {} {return obj}\n    method make {} {return 1}\n}\nset f [F new]\nputs [$f make][F ^make]\n",
        "oo::class create F {\n    classmethod make {} {return obj}\n    method ^make {} {return 1}\n}\nset f [F new]\nputs [$f ^make][F make]\n",
    ] {
        assert_renamed_from_everywhere(&[program]);
    }
}

#[test]
fn a_rename_of_a_class_method_reaches_instances_in_other_files() {
    const BASE: &str = "oo::class create B {\n    classmethod ^make {} {return obj}\n}\n";
    for files in [
        [BASE, "set b [B new]\nputs [$b ^make][B ^make]\n"],
        [
            BASE,
            "oo::class create S {\n    superclass B\n    method run {} {my ^make}\n}\nset s [S new]\nputs [$s ^make][S ^make][$s run]\n",
        ],
        // Instances run the later method, so its rename leaves the class alone.
        [
            "oo::class create B {\n    classmethod make {} {return obj}\n    method ^make {} {return 1}\n}\n",
            "set b [B new]\nputs [$b ^make][B make]\n",
        ],
        [
            "oo::class create B {\n    classmethod ^make {} {return obj}\n    method make {} {return 1}\n}\n",
            "set b [B new]\nputs [$b make][B ^make]\n",
        ],
    ] {
        assert_renamed_from_everywhere(&files);
    }
}

/// `upvar 1 n v` finds what the caller's frame holds under `n`, so a rename
/// would leave the helper with nothing to read.
#[test]
fn a_shared_variable_that_a_helper_reads_by_name_is_not_renamed() {
    for program in [
        "proc readCaller {} {upvar 1 n v; return $v}\nset |n 4\nputs [readCaller]\n",
        "proc readCaller {} {upvar 1 n v; return $v}\nnamespace eval a {\n    variable |n 4\n    proc get {} {variable n; readCaller}\n}\nputs [a::get]\n",
    ] {
        let unchanged = vec![program.replace('|', "")];
        assert_eq!(renamed_in(Lsp::tcl9(), &[program], "total").1, unchanged);
    }
}

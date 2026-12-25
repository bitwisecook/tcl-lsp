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

//! How `tcl explore` counts the reads a namespace command makes.

use super::*;

#[test]
fn explore_counts_namespace_substitutions_as_reads() {
    let source = r"
namespace eval ::ns {}
proc x {arg} {return $::seen}
proc qualified {arg} {return $::ns::v}
proc via_global {arg} {global seen; return $seen}
proc via_variable {arg} {variable seen; return $seen}
proc via_set {arg} {return [set ::seen]}
proc caller {arg} {return [x $arg]}
proc local {seen} {return $seen}
proc literal {arg} {return {$::seen}}
";
    let output = run_tcl(&[
        "explore",
        "--source",
        source,
        "--show",
        "interproc",
        "--json",
    ]);
    let result: serde_json::Value = serde_json::from_str(&output).expect("explorer JSON");
    let summaries = result["interprocedural"]
        .as_array()
        .expect("procedure summaries");
    for (name, pure) in [
        ("::x", false),
        ("::qualified", false),
        ("::via_global", false),
        ("::via_variable", false),
        ("::via_set", false),
        ("::caller", false),
        ("::local", true),
        ("::literal", true),
    ] {
        let summary = summaries
            .iter()
            .find(|row| row["name"] == name)
            .expect(name);
        assert_eq!(summary["pure"].as_bool(), Some(pure), "{summary}");
        assert_eq!(summary["writesGlobal"].as_bool(), Some(false), "{summary}");
    }
}

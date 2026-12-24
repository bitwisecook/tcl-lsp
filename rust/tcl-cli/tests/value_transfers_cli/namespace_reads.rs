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

#[test]
fn explore_uses_the_array_base_to_classify_namespace_effects() {
    let source = r#"
namespace eval ::ns {}
proc local {v} {set a(::seen) $v; return $a(::seen)}
proc outer {v} {set ::a(seen) $v; return $::a(seen)}
proc plain {v} {set a(seen) $v; return $a(seen)}
proc linked {v} {global b; set b(::seen) $v; return $b(::seen)}
proc global_link {v} {global ::ns::c; set c(::seen) $v; return $c(::seen)}
proc namespace_link {v} {variable ::ns::d; set d(::seen) $v; return $d(::seen)}
proc dynamic_link {v suffix} {global ::ns::e$suffix; set e1(::seen) $v; return $e1(::seen)}
proc quoted_link {v} {global "::ns::f"; set f(::seen) $v; return $f(::seen)}
proc quoted_declaration {} {global "::ns::c"; return ok}
proc escaped_declaration {} {variable ::ns::\x64; return ok}
proc empty_declaration {} {global ::; return ok}
proc empty_link {v} {global ::; set {} $v; return [set {}]}
proc expanded_declaration {} {global {*}{::ns::c}; return ok}
proc expanded_link {v} {global {*}{::ns::g}; set g(::seen) $v; return $g(::seen)}
proc dynamic_expansion {names} {global {*}$names; return ok}
"#;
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
    for (name, pure, writes_global) in [
        ("::local", true, false),
        ("::outer", false, true),
        ("::plain", true, false),
        ("::linked", false, true),
        ("::global_link", false, true),
        ("::namespace_link", false, true),
        ("::dynamic_link", false, true),
        ("::quoted_link", false, true),
        ("::quoted_declaration", false, false),
        ("::escaped_declaration", false, false),
        ("::empty_declaration", false, false),
        ("::empty_link", false, true),
        ("::expanded_declaration", false, false),
        ("::expanded_link", false, true),
        ("::dynamic_expansion", false, true),
    ] {
        let summary = summaries
            .iter()
            .find(|row| row["name"] == name)
            .expect(name);
        assert_eq!(summary["pure"].as_bool(), Some(pure), "{summary}");
        assert_eq!(
            summary["writesGlobal"].as_bool(),
            Some(writes_global),
            "{summary}"
        );
    }
}

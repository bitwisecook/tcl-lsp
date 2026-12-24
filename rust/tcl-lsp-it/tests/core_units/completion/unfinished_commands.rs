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

//! Completion inside a command that is still being written: an unclosed
//! bracket (#3278), a command in an array index (#3019), and the dispatches on
//! the current object other than `my` (#2602).

use tcl_diagnostics::analyser::Analyser;
use tcl_ide_assist::completion::completions;

/// The labels offered at `|`.
fn labels(marked: &str, dialect: &str) -> Vec<String> {
    crate::install_surfaces();
    let at = marked.find('|').expect("a cursor");
    let source = marked.replacen('|', "", 1);
    let before = &source[..at];
    let line = u32::try_from(before.matches('\n').count()).unwrap();
    let start = before.rfind('\n').map_or(0, |newline| newline + 1);
    let character = u32::try_from(before[start..].encode_utf16().count()).unwrap();
    let analysis = Analyser::new().analyse(&source, dialect);
    let environment = tcl_registry::model::ingress::resolve_environment(dialect);
    let driver = environment.default_context_registry();
    completions(
        &source,
        line,
        character,
        &analysis,
        Some(driver.commands().facts()),
        None,
        environment.analyser_profile(),
    )
    .into_iter()
    .map(|item| item.label)
    .collect()
}

#[test]
fn a_subcommand_completes_before_its_bracket_is_closed_3278() {
    for source in [
        "puts [string le|",
        "puts [string le|\nputs done\n",
        "puts \"x [string le|",
        "puts \"x [string le|\"",
        "puts \"x [string le|]\"",
        "puts \"$a([string le|\"",
        "puts $a([string le|])",
        "expr {\"$b [string le|\"}",
        "expr {$a([string le|",
        "expr {$a([string le|])}",
        "puts [namespace eval n {set c [string le|]}]",
        "proc p {} {\n    puts [string le|\n}\n",
        "proc p {} {\n    puts [string le|\n",
        "proc p {} { apply {{} { puts [string le|] }} }",
        "oo::class create C { method go {} { puts [string le|] } }",
        "after 10 {puts [string le|]}",
    ] {
        for dialect in ["tcl8.6", "tcl9.0"] {
            assert_eq!(labels(source, dialect), ["length"], "{dialect}: {source}");
        }
    }
    let commands = labels("proc greet {} {}\nputs [gree|", "tcl8.6");
    assert!(
        commands.iter().any(|label| label == "greet"),
        "{commands:?}"
    );
}

#[test]
fn a_subcommand_completes_in_a_procedure_defined_by_a_method_3458() {
    let source =
        "oo::class create C {method m {} {proc z {} {return [string le| abc]}; return [z]}}";
    for dialect in ["tcl8.6", "tcl9.0"] {
        assert_eq!(labels(source, dialect), ["length"], "{dialect}");
    }
}

#[test]
fn literal_brackets_open_no_command_3278() {
    for source in [
        "puts {[string le|}",
        "puts \\[string le|",
        "# [string le|\n",
        "puts {[string le|]}",
    ] {
        let offered = labels(source, "tcl8.6");
        assert!(!offered.iter().any(|label| label == "length"), "{source}");
    }
}

#[test]
fn the_current_object_completes_its_methods_2602() {
    let class = |body: &str| {
        format!(
            "oo::class create Shape {{\n    method area {{}} {{ return 0 }}\n    method Internal {{}} {{}}\n    method go {{}} {{ {body} }}\n}}\n"
        )
    };
    let has = |labels: &[String], name: &str| labels.iter().any(|label| label == name);
    for (body, dialect, reaches_unexported) in [
        ("my |", "tcl8.6", true),
        ("my |", "tcl9.0", true),
        ("[self] |", "tcl8.6", false),
        ("[self] |", "tcl9.0", false),
        ("after 10 [callback |]", "tcl9.0", true),
        ("after 10 [mymethod |]", "tcl9.0", true),
    ] {
        let offered = labels(&class(body), dialect);
        for method in ["area", "go"] {
            assert!(has(&offered, method), "{dialect} {body}: {offered:?}");
        }
        for method in ["Internal", "variable"] {
            assert_eq!(
                has(&offered, method),
                reaches_unexported,
                "{dialect} {body}: {offered:?}"
            );
        }
        assert!(offered.len() < 40, "{dialect} {body}: {}", offered.len());
    }
}

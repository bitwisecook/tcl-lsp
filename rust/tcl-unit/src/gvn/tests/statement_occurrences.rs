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

//! Purity, state writes and the occurrences one statement contributes, including embedded command substitutions.

use super::*;

// Embedded command-substitution scanning.

#[test]
fn scan_bracketed_commands_simple() {
    let out = scan_bracketed_commands("[llength $x]", fixture_config("tcl9.1"));
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].0, "llength");
    assert_eq!(out[0].1, vec!["$x".to_string()]);
}

#[test]
fn scan_bracketed_commands_nested() {
    let out = scan_bracketed_commands("[set v [lindex $x 0]]", fixture_config("tcl9.1"));
    // Outer pair + inner pair.
    assert_eq!(out.len(), 2);
    assert_eq!(out[0].0, "set");
    assert_eq!(out[1].0, "lindex");
}

#[test]
fn scan_bracketed_commands_skips_braced_regions() {
    let out = scan_bracketed_commands("{[not a command]}", fixture_config("tcl9.1"));
    assert_eq!(
        out,
        [] as [(std::string::String, std::vec::Vec<std::string::String>); 0]
    );
}

#[test]
fn scan_bracketed_commands_handles_backslash_escape() {
    // `\[` shouldn't start a region.
    let out = scan_bracketed_commands("hello \\[world]", fixture_config("tcl9.1"));
    assert_eq!(
        out,
        [] as [(std::string::String, std::vec::Vec<std::string::String>); 0]
    );
}

#[test]
fn bracketed_command_keeps_braced_and_quoted_words() {
    let commands = scan_bracketed_commands("[list {a b c} \"d e\" f]", fixture_config("tcl9.1"));
    let [(cmd, args)] = commands.as_slice() else {
        panic!("expected one command")
    };
    assert_eq!(cmd, "list");
    assert_eq!(args, &["{a b c}".to_string(), "\"d e\"".into(), "f".into()]);
}

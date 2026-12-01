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

//! Rewritten from `tcl-compiler/src/var_escape/info_subcommands.rs` (item
//! 264a). The originals classified subcommands through the `#[cfg(test)]`
//! `is_frame_inspecting_info_subcommand` and `is_safe_info_subcommand`
//! fixtures (Tcl 9.0); these read whether the escape analysis of
//! `info <subcommand>` under Tcl 9.0 spills the frame.

use crate::unit_p10::support::top_level_escape;

fn spills(subcommand: &str) -> bool {
    top_level_escape(&format!("info {subcommand}"), "tcl9.0").dynamic_barrier()
}

#[test]
fn frame_inspecting_set_is_pessimistic() {
    crate::install_surfaces();
    for sub in [
        "level",
        "frame",
        "vars",
        "locals",
        "coroutine",
        "errorstack",
    ] {
        assert!(spills(sub), "{sub}");
    }
}

/// Each subcommand gets the operands its syntax requires, so only the
/// subcommand's own classification decides.
#[test]
fn interpreter_global_set_is_safe() {
    crate::install_surfaces();
    for (sub, operands) in [
        ("body", " p"),
        ("args", " p"),
        ("commands", ""),
        ("procs", ""),
        ("tclversion", ""),
        ("patchlevel", ""),
        ("loaded", ""),
        ("exists", " x"),
        ("globals", ""),
        ("constants", ""),
    ] {
        assert_eq!(
            !spills(&format!("{sub}{operands}")),
            sub != "constants",
            "{sub} classification"
        );
    }
}

#[test]
fn unknown_subcommand_neither_safe_nor_frame_inspecting() {
    crate::install_surfaces();
    assert!(spills("totally_made_up"));
    assert!(spills("cancel"));
    assert!(spills("constants"));
    assert!(!spills("consts"));
}

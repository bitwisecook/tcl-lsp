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

//! Variable-name and array-element candidates.

use super::*;

/// Labels of `$`-completion at `(line, character)` under Tcl 8.6.
fn dollar_labels(src: &str, line: u32, character: u32) -> Vec<String> {
    let analysis = analyse_for(src, "tcl8.6");
    let registry = CommandRegistry::build_default();
    completions(
        src,
        line,
        character,
        &analysis,
        Some(&registry),
        None,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    )
    .into_iter()
    .map(|item| item.label)
    .collect()
}

// tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1.0: `proc q {} {set local 1;
// uplevel 1 {set local}}; q` raises `can't read "local"` (the body runs in
// the caller's frame), while `uplevel 0 {set local}` reads the proc's own.

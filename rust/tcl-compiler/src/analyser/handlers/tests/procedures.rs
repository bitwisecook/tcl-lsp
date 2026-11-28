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

//! `proc` declarations, the body walk, parameter traits and the global `unknown` handler.

use super::*;

#[test]
fn handle_proc_too_few_args_returns_false() {
    let mut a = Analyser::new();
    let handled = a.handle_proc_command(
        "proc",
        &["foo".to_string()],
        &[esc_tok(span(0, 3))],
        &[],
        &[],
    );
    assert!(!handled);
    assert_eq!(a.result.all_procs.len(), 0);
}

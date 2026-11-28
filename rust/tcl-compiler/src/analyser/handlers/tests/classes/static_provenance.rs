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

//! The static reading behind class-creation proofs: `if` conditions, control arms, completions and literal values.

use super::*;

#[test]
fn builtin_next_completion_requires_the_actual_mro_end() {
    assert_eq!(
        Analyser::builtin_next_completion(&tcl_registry::definer::TCLOO_GRAMMAR, "unknown", 0, 2,),
        None
    );
    assert_eq!(
        Analyser::builtin_next_completion(&tcl_registry::definer::TCLOO_GRAMMAR, "unknown", 1, 2,),
        Some(true)
    );
}

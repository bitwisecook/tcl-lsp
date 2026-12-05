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

//! Gather every Tcl-local name mentioned by an SSA function.
//!
//! Seeds [`super::state::CfgState::known_names`] before the
//! per-block walk runs.

use std::collections::HashSet;

use tcl_lowering::ssa::SsaFunction;

/// Collect every variable name that has at least one SSA
/// definition, use, or phi appearance across *ssa*'s blocks,
/// plus every name in *params*.
#[must_use]
pub fn collect_known_names_from_cfg<I: IntoIterator<Item = String>>(
    params: I,
    ssa: &SsaFunction,
) -> HashSet<String> {
    let mut names: HashSet<String> = params.into_iter().collect();
    for block in ssa.blocks.values() {
        for phi in &block.phis {
            names.insert(ssa.var_name(phi.name).to_owned());
        }
        for stmt in &block.statements {
            for &sym in stmt.defs.keys() {
                names.insert(ssa.var_name(sym).to_owned());
            }
            for &sym in stmt.uses.keys() {
                names.insert(ssa.var_name(sym).to_owned());
            }
        }
    }
    names
}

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

//! The propagation pass: entry seeds, incoming external globals, formal seeds, opaque accesses and retained availability.

use super::*;

#[test]
fn version_zero_seed_provenance_does_not_use_display_name() {
    let cfg = tcl_binding::command_binding::cfg::Function::new("::top", "entry");
    let mut ssa = SsaFunction::trivial("::top", cfg.entry, cfg.block_names().to_vec());
    let symbol = ssa.intern_var("::formal");
    let uses = HashMap::from([(symbol, 0)]);
    let global_seed = HashMap::from([((symbol, 0), TaintLattice::conservative_global_seed())]);
    let formal_entry = HashMap::from([((symbol, 0), TaintLattice::tainted())]);
    assert!(!join_uses(&uses, &global_seed).is_tainted());
    assert!(join_uses(&uses, &formal_entry).is_tainted());
    assert!(global_seed[&(symbol, 0)].is_conservative_global_seed_only());
    assert!(
        !global_seed[&(symbol, 0)]
            .join(TaintLattice::tainted())
            .is_conservative_global_seed_only()
    );
}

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

use super::*;

use tcl_compiler::interprocedural::InterproceduralAnalysis;

#[test]
fn resolved_store_observer_advice_preserves_literal_sigil_and_scalar_names() {
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // This is the store-observer suppression gate, not a current Native
    // trace, reaching cell, SSA use or deletion proof.
    let mut context = PassContext::new("", InterproceduralAnalysis::default());
    let traced = ["counter".to_owned(), "café".to_owned()]
        .into_iter()
        .collect();
    assert!(dead_store_name_observed(
        &context,
        "counter",
        Some(&traced),
        true,
        &[]
    ));
    assert!(!dead_store_name_observed(
        &context,
        "$counter",
        Some(&traced),
        true,
        &[]
    ));
    assert!(!dead_store_name_observed(
        &context,
        "café(open",
        Some(&traced),
        true,
        &[]
    ));
    assert!(dead_store_name_observed(
        &context,
        "café(key)",
        Some(&traced),
        true,
        &[]
    ));
    context.cross_event_vars.insert("$counter".into());
    assert!(dead_store_name_observed(
        &context,
        "$counter(key)",
        None,
        true,
        &[]
    ));
    assert!(!dead_store_name_observed(
        &context,
        "counter",
        None,
        true,
        &[]
    ));
}

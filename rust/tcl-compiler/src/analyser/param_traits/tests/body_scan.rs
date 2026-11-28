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

//! The deep pass: descent through bodies and lambdas, its depth bound and the merge with the shallow pass.

use super::*;

#[test]
fn merge_traits_unions_shallow_and_deep() {
    let mut shallow: HashMap<String, HashSet<ProcArgTrait>> = HashMap::new();
    shallow
        .entry("p1".into())
        .or_default()
        .insert(ProcArgTrait::VarRead);
    let mut deep: HashMap<String, HashSet<ProcArgTrait>> = HashMap::new();
    deep.entry("p1".into())
        .or_default()
        .insert(ProcArgTrait::Eval);
    deep.entry("p2".into())
        .or_default()
        .insert(ProcArgTrait::Body);

    let merged = merge_traits(shallow, deep);
    // p1 gains Eval from deep without losing VarRead from shallow.
    assert!(merged.get("p1").unwrap().contains(&ProcArgTrait::VarRead));
    assert!(merged.get("p1").unwrap().contains(&ProcArgTrait::Eval));
    // p2 (deep-only) lands in the merged map.
    assert!(merged.get("p2").unwrap().contains(&ProcArgTrait::Body));
}

#[test]
fn merge_traits_with_empty_deep_returns_shallow_unchanged() {
    let mut shallow: HashMap<String, HashSet<ProcArgTrait>> = HashMap::new();
    shallow
        .entry("p1".into())
        .or_default()
        .insert(ProcArgTrait::VarWrite);
    let merged = merge_traits(shallow.clone(), HashMap::new());
    assert_eq!(merged.get("p1"), shallow.get("p1"));
}

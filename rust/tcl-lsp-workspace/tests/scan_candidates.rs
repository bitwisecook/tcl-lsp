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

use std::path::{Path, PathBuf};

use tcl_lsp_workspace::collect_tcl_files;
use tcl_source_store::MemoryStore;

#[test]
fn candidate_budget_is_shared_across_roots() {
    let store = MemoryStore::new();
    store.try_upsert("first/one.tcl", Vec::<u8>::new()).unwrap();
    store
        .try_upsert("second/two.tcl", Vec::<u8>::new())
        .unwrap();
    let mut paths = Vec::new();

    assert!(collect_tcl_files(&store, Path::new("first"), 1, &mut paths));
    assert!(!collect_tcl_files(
        &store,
        Path::new("second"),
        1,
        &mut paths
    ));
    assert_eq!(paths, [PathBuf::from("first/one.tcl")]);
}

#[test]
fn an_unreadable_root_makes_coverage_incomplete() {
    let store = MemoryStore::new();
    store.try_upsert("first/one.tcl", Vec::<u8>::new()).unwrap();
    let mut paths = Vec::new();

    assert!(collect_tcl_files(&store, Path::new("first"), 2, &mut paths));
    assert!(!collect_tcl_files(
        &store,
        Path::new("missing"),
        2,
        &mut paths
    ));
    assert_eq!(paths, [PathBuf::from("first/one.tcl")]);
}

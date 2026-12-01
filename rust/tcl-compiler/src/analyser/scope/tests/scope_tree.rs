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

//! The scope tree itself: `current_scope`, `define_var`, `record_var_read`, the configured scanners and the scope walk.

use super::*;

#[test]
fn current_scope_defaults_to_global() {
    let a = Analyser::new();
    assert_eq!(a.current_scope().name, "::");
    assert_eq!(a.current_scope().kind, ScopeKind::Global);
}

#[test]
fn current_scope_follows_path() {
    let mut a = make_analyser_with_namespace("ns1");
    a.current_scope_path = vec![0];
    assert_eq!(a.current_scope().name, "ns1");
    assert_eq!(a.current_scope().kind, ScopeKind::Namespace);
}

#[test]
fn walk_scopes_from_root_visits_all() {
    let mut a = Analyser::new();
    let mut ns = Scope::new(ScopeKind::Namespace, "ns1");
    ns.children.push(Scope::new(ScopeKind::Proc, "::ns1::p"));
    a.result.global_scope.children.push(ns);
    a.result
        .global_scope
        .children
        .push(Scope::new(ScopeKind::Namespace, "ns2"));
    let paths = a.walk_scopes_from(&[]);
    assert_eq!(paths, vec![vec![], vec![0], vec![0, 0], vec![1]]);
}

/// Depth coverage: `walk_scopes_helper` recurses once per nested
/// [`Scope`] child, with no depth cap of its own. Transitively bounded to
/// `analyser::commands::MAX_BODY_DEPTH` (256) by the analyser pass
/// that builds the `Scope` tree today, so this is defence-in-depth /
/// consistency with every other full-tree walker in this crate, not a
/// currently-reproducible crash. 2000 levels is comfortably past this
/// new cap; the assertion is that `walk_scopes_from` returns at all,
/// not what it returns.
#[test]
fn deeply_nested_scopes_survive_walk_scopes_from() {
    const DEPTH: usize = 2000;
    let mut a = Analyser::new();
    let mut leaf = Scope::new(ScopeKind::Proc, "::leaf");
    for i in 0..DEPTH {
        let mut wrapper = Scope::new(ScopeKind::Namespace, format!("ns{i}"));
        wrapper.children.push(leaf);
        leaf = wrapper;
    }
    a.result.global_scope.children.push(leaf);
    let paths = a.walk_scopes_from(&[]);
    assert_ne!(paths, [] as [std::vec::Vec<usize>; 0]);
}

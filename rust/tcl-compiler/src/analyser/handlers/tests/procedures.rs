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

#[test]
fn handle_proc_walks_body_set_defines_local() {
    // The body walk dispatches `set x 1` against the procedure scope, so
    // the local lands there and not in the global scope.
    let a = analysed("proc foo {} {set x 1}\n");
    let proc_scope = &a.result.global_scope.children[0];
    assert!(
        proc_scope.variables.contains_key("x"),
        "body walk should land 'x' in proc scope; vars: {:?}",
        proc_scope.variables.keys().collect::<Vec<_>>()
    );
    assert!(!a.result.global_scope.variables.contains_key("x"));
}

#[test]
fn handle_proc_walks_body_global_falls_into_proc_scope() {
    // `global a b` inside a procedure body binds both names in the
    // procedure scope, so the body's later reads and writes resolve.
    let a = analysed("proc foo {} {global a b}\n");
    let proc_scope = &a.result.global_scope.children[0];
    assert!(proc_scope.variables.contains_key("a"));
    assert!(proc_scope.variables.contains_key("b"));
}

#[test]
fn handle_proc_nested_proc_creates_nested_scopes() {
    // The body walk dispatches `proc` inside the body, creating a nested
    // procedure scope under the outer one.
    let a = analysed("proc outer {} {proc inner {} {}}\n");
    // Outer proc registered.
    assert!(a.result.all_procs.contains_key("::outer"));
    // A nested definition homes to the enclosing proc's *defining*
    // namespace (`command_resolution_namespace` /
    // `advance_command_resolution_namespace`), not to a namespace named
    // after the proc. ``outer`` is unqualified, so its defining namespace
    // is ``::`` and the nested ``inner`` qualifies as ``::inner``.
    assert!(a.result.all_procs.contains_key("::inner"));
    // Outer's proc scope holds the nested proc scope as a child.
    let outer_scope = &a.result.global_scope.children[0];
    assert_ne!(
        outer_scope.children,
        [] as [crate::analyser::types::Scope; 0]
    );
    assert_eq!(
        outer_scope.children[0].kind,
        crate::analyser::types::ScopeKind::Proc,
    );
    assert_eq!(outer_scope.children[0].name, "inner");
}

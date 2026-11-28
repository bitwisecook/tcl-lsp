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

//! The namespace a command resolves in and the settlement of each call against local, global and deleted definitions.

use super::*;

#[test]
fn command_resolution_namespace_global_returns_root() {
    let a = Analyser::new();
    assert_eq!(a.command_resolution_namespace(&[]), "::");
}

#[test]
fn command_resolution_namespace_single_relative() {
    let a = make_analyser_with_namespace("ns1");
    assert_eq!(a.command_resolution_namespace(&[0]), "::ns1");
}

#[test]
fn command_resolution_namespace_absolute_rebases() {
    let mut a = make_analyser_with_namespace("outer");
    // Add an absolute child namespace.
    a.result.global_scope.children[0]
        .children
        .push(Scope::new(ScopeKind::Namespace, "::abs"));
    // Path [0, 0] should rebase at ::abs, not nest under outer.
    assert_eq!(a.command_resolution_namespace(&[0, 0]), "::abs");
}

/// A proc scope resolves in its own **defining** namespace, so a
/// qualified-name proc declared at the top level still answers `::ns1`
/// (a purely lexical walk would answer `::`).
#[test]
fn command_resolution_namespace_uses_a_procs_defining_namespace() {
    let mut a = Analyser::new();
    a.result
        .global_scope
        .children
        .push(Scope::new(ScopeKind::Proc, "::ns1::myproc"));
    assert_eq!(a.command_resolution_namespace(&[0]), "::ns1");
}

#[test]
fn command_resolution_namespace_nested_proc_keeps_the_enclosing_namespace() {
    let mut a = Analyser::new();
    let mut ns = Scope::new(ScopeKind::Namespace, "ns1");
    ns.children
        .push(Scope::new(ScopeKind::Proc, "::ns1::myproc"));
    a.result.global_scope.children.push(ns);
    assert_eq!(a.command_resolution_namespace(&[0, 0]), "::ns1");
}

/// The Method-scope namespace rule: a `TclOO` method (flagged) resolves
/// globally; a snit/itcl method (unflagged) resolves in the class's
/// defining namespace, like a proc.
#[test]
fn method_scope_namespace_honours_oo_global_resolution() {
    let flagged = {
        let mut m = Scope::new(ScopeKind::Method, "::pkg::C::m");
        m.oo_global_resolution = true;
        m
    };
    assert_eq!(
        advance_command_resolution_namespace("::pkg", &flagged),
        "::"
    );
    let unflagged = Scope::new(ScopeKind::Method, "::pkg::C::m");
    assert_eq!(
        advance_command_resolution_namespace("::pkg", &unflagged),
        "::pkg::C",
    );
}

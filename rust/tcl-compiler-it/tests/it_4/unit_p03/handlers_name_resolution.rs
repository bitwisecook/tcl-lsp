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

//! Moved from `tcl-compiler/src/analyser/handlers/tests/name_resolution.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_diagnostics::analyser::Analyser;
use tcl_lexer::Span;
use tcl_lexer::Token;
use tcl_lexer::TokenType;

fn esc_tok(span: Span) -> Token {
    Token::new(TokenType::Esc, span)
}

fn str_tok(span: Span) -> Token {
    Token {
        kind: TokenType::Str,
        span,
        content_offset: 1,
        in_quote: false,
    }
}

fn span(start: u32, end: u32) -> Span {
    Span::new(start, end)
}

// resolve_proc_call

#[test]
fn resolve_proc_call_absolute_qualified_name() {
    crate::install_surfaces();
    // ``::foo`` resolves directly when registered.
    let mut a = Analyser::new();
    a.handle_proc_command(
        "proc",
        &["foo".to_string(), String::new(), String::new()],
        &[
            esc_tok(span(5, 8)),
            str_tok(span(9, 11)),
            str_tok(span(12, 14)),
        ],
        &[],
        &[],
    );
    let resolved = a.resolve_proc_call("::foo", &[]);
    assert!(resolved.is_some());
    assert_eq!(resolved.unwrap().qualified_name, "::foo");
}

#[test]
fn resolve_proc_call_bare_name_walks_namespace_chain() {
    // ``foo`` declared inside ``ns1`` is found when resolved
    // from ``ns1``'s scope.
    use tcl_diagnostics::analyser::types::Scope;
    use tcl_model::scope::ScopeKind;
    crate::install_surfaces();
    let mut a = Analyser::new();
    a.result
        .global_scope
        .children
        .push(Scope::new(ScopeKind::Namespace, "ns1"));
    a.handle_proc_command(
        "proc",
        &["foo".to_string(), String::new(), String::new()],
        &[
            esc_tok(span(5, 8)),
            str_tok(span(9, 11)),
            str_tok(span(12, 14)),
        ],
        &[],
        &[0],
    );
    // Resolve from inside ns1 — should find ::ns1::foo.
    let resolved = a.resolve_proc_call("foo", &[0]);
    assert!(resolved.is_some());
    assert_eq!(resolved.unwrap().qualified_name, "::ns1::foo");
}

#[test]
fn resolve_proc_call_falls_back_to_global() {
    // Bare ``foo`` declared at global is found from any scope.
    use tcl_diagnostics::analyser::types::Scope;
    use tcl_model::scope::ScopeKind;
    crate::install_surfaces();
    let mut a = Analyser::new();
    a.handle_proc_command(
        "proc",
        &["foo".to_string(), String::new(), String::new()],
        &[
            esc_tok(span(5, 8)),
            str_tok(span(9, 11)),
            str_tok(span(12, 14)),
        ],
        &[],
        &[],
    );
    a.result
        .global_scope
        .children
        .push(Scope::new(ScopeKind::Namespace, "ns1"));
    // Resolve from inside ns1 — chain misses ::ns1::foo,
    // falls back to ::foo.
    let resolved = a.resolve_proc_call("foo", &[0]);
    assert!(resolved.is_some());
    assert_eq!(resolved.unwrap().qualified_name, "::foo");
}

#[test]
fn resolve_proc_call_does_not_walk_ancestor_namespaces() {
    // Real Tcl bareword resolution is exactly two levels — current
    // namespace, then global — absent an explicit `namespace path`. A
    // proc defined in a *grandparent* namespace must not resolve for a
    // bare call from a nested `::a::b::c` scope.
    use tcl_diagnostics::analyser::types::Scope;
    use tcl_model::scope::ScopeKind;
    crate::install_surfaces();
    let mut a = Analyser::new();
    let mut ns_a = Scope::new(ScopeKind::Namespace, "a");
    let mut ns_b = Scope::new(ScopeKind::Namespace, "b");
    ns_b.children.push(Scope::new(ScopeKind::Namespace, "c"));
    ns_a.children.push(ns_b);
    a.result.global_scope.children.push(ns_a);
    // scope_path [0] = ::a — define `foo` there.
    a.handle_proc_command(
        "proc",
        &["foo".to_string(), String::new(), String::new()],
        &[
            esc_tok(span(5, 8)),
            str_tok(span(9, 11)),
            str_tok(span(12, 14)),
        ],
        &[],
        &[0],
    );
    // Resolving from ::a::b::c (scope_path [0, 0, 0]) must NOT reach
    // the grandparent's ::a::foo.
    assert!(
        a.resolve_proc_call("foo", &[0, 0, 0]).is_none(),
        "a grandparent-namespace proc must not resolve for a bare call",
    );
    // Control: resolving directly from ::a still finds it.
    assert!(a.resolve_proc_call("foo", &[0]).is_some());
}

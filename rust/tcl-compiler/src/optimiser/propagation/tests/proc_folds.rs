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

//! O103: calls to pure procedures folded to their constant return, name resolution and the rebindings that withdraw the fold.

use super::*;

#[test]
fn resolve_proc_qname_walks_namespace_chain() {
    // Two procs in `::ns`; a bare `inner` call from `::ns` resolves to
    // `::ns::inner`, not the (absent) root `::inner`.
    let module = crate::lowering::lower_to_ir(
        "namespace eval ::ns {\n proc inner {} { return 1 }\n proc outer {} { inner }\n}",
        &registry(),
    );
    let ia = crate::interprocedural::build_interprocedural_analysis(
        &module,
        &registry(),
        None,
        crate::interprocedural::ObjectTypeMap::none(),
        crate::realm::CommandBindingRealm::none(),
        None,
    );
    assert!(
        fixture_id_if_present(&ia.procedures, "::ns::inner").is_some(),
        "expected ::ns::inner in IA, got {:?}",
        ia.procedures.keys().collect::<Vec<_>>(),
    );
    assert_eq!(
        resolve_proc_qname("inner", "::ns", &ia).as_deref(),
        Some("::ns::inner"),
        "bare call should resolve against the enclosing namespace",
    );
    // An absolute spelling is taken as-is.
    assert_eq!(
        resolve_proc_qname("::ns::inner", "::other", &ia).as_deref(),
        Some("::ns::inner"),
    );
    // A bare call with no matching namespace candidate fails to resolve.
    assert_eq!(resolve_proc_qname("missing", "::ns", &ia), None);
    // From the root namespace a bare `inner` does *not* reach `::ns::inner`.
    assert_eq!(resolve_proc_qname("inner", "::", &ia), None);
}

#[test]
fn resolve_proc_qname_does_not_walk_ancestor_namespaces() {
    // Real Tcl bareword resolution is exactly two levels — current
    // namespace, then global — absent an explicit `namespace path`.
    // `::a::b::c::caller`'s body calling bare `foo` must NOT resolve to
    // a `::a::foo` defined in a *grandparent* namespace: real tclsh
    // raises "invalid command name" there, it does not silently walk up
    // to find `::a::foo`.
    let module = crate::lowering::lower_to_ir(
        "namespace eval ::a {\n proc foo {} { return 1 }\n namespace eval b {\n  namespace eval c {\n   proc caller {} { foo }\n  }\n }\n}",
        &registry(),
    );
    let ia = crate::interprocedural::build_interprocedural_analysis(
        &module,
        &registry(),
        None,
        crate::interprocedural::ObjectTypeMap::none(),
        crate::realm::CommandBindingRealm::none(),
        None,
    );
    assert!(
        fixture_id_if_present(&ia.procedures, "::a::foo").is_some(),
        "expected ::a::foo in IA, got {:?}",
        ia.procedures.keys().collect::<Vec<_>>(),
    );
    assert_eq!(
        resolve_proc_qname("foo", "::a::b::c", &ia),
        None,
        "a grandparent-namespace proc must not resolve for a bare call",
    );
    // Control: the *direct* enclosing namespace still resolves.
    let module2 = crate::lowering::lower_to_ir(
        "namespace eval ::a::b::c {\n proc foo {} { return 1 }\n proc caller {} { foo }\n}",
        &registry(),
    );
    let ia2 = crate::interprocedural::build_interprocedural_analysis(
        &module2,
        &registry(),
        None,
        crate::interprocedural::ObjectTypeMap::none(),
        crate::realm::CommandBindingRealm::none(),
        None,
    );
    assert_eq!(
        resolve_proc_qname("foo", "::a::b::c", &ia2).as_deref(),
        Some("::a::b::c::foo"),
    );
}

#[test]
fn resolve_proc_qname_relative_dotted_word_prefers_current_namespace() {
    // A relative *dotted* word (`ns2::inner`, containing `::` but not
    // starting with it) must resolve against the current namespace
    // first, not be rooted straight at global — the same rule
    // `bareword_resolution_candidates` documents (confirmed against
    // tclsh 9.0.4). Two procs of this shape exist here, one nested
    // under `::ns` and one at the root; a bare `ns2::inner` call from
    // inside `::ns` must reach the nearer one.
    let module = crate::lowering::lower_to_ir(
        "proc ns2::inner {} { return 1 }\n\
             namespace eval ::ns {\n proc ns2::inner {} { return 2 }\n proc caller {} { ns2::inner }\n}",
        &registry(),
    );
    let ia = crate::interprocedural::build_interprocedural_analysis(
        &module,
        &registry(),
        None,
        crate::interprocedural::ObjectTypeMap::none(),
        crate::realm::CommandBindingRealm::none(),
        None,
    );
    assert!(fixture_id_if_present(&ia.procedures, "::ns2::inner").is_some());
    assert!(fixture_id_if_present(&ia.procedures, "::ns::ns2::inner").is_some());
    assert_eq!(
        resolve_proc_qname("ns2::inner", "::ns", &ia).as_deref(),
        Some("::ns::ns2::inner"),
        "a relative dotted call must prefer the current-namespace proc \
             over the root one",
    );
    // Falls back to the root proc when there is no current-namespace
    // candidate.
    assert_eq!(
        resolve_proc_qname("ns2::inner", "::other", &ia).as_deref(),
        Some("::ns2::inner"),
    );
}

/// Run the propagation pass with `ctx.command_mutations` populated —
/// the piece `optimise_raw` (used by the O129 trust-gate test) never
/// wires (it doesn't set `cu.interproc` either, so it can't drive
/// O103 at all) and a bare `PassContext::new` + `run` leaves at its
/// all-trusting `Default`. Mirrors the whole-module scan every real
/// production entry point (`optimise_unit_raw`, `find_dead_stores`,
/// `optimise_by_pass`) performs before running passes.
fn run_pass_with_command_mutations(source: &str) -> Vec<Optimisation> {
    let profile = tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
    let registry = CommandRegistry::build_default().project_for_profile(profile);
    let cu = CompilationUnit::build_for_profile(source, &registry, false, profile)
        .with_interprocedural(&registry, Some(profile));
    let mut ctx = crate::optimiser::manager::build_pass_context(&cu, &registry, Some(profile));
    run(&mut ctx, &cu);
    ctx.optimisations
}

#[test]
fn parse_cmd_subst_head_rejects_metachars() {
    assert_eq!(parse_cmd_subst_head("::answer"), Some("::answer"));
    assert_eq!(parse_cmd_subst_head("::answer 1 2"), Some("::answer"));
    assert_eq!(parse_cmd_subst_head("  ::answer"), Some("::answer"));
    assert_eq!(parse_cmd_subst_head(""), None);
    // Leading `$` / `[` / `{` / `"` → would re-substitute.
    assert_eq!(parse_cmd_subst_head("$cmd"), None);
    assert_eq!(parse_cmd_subst_head("[cmd]"), None);
}

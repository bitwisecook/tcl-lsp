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

//! The BPF-Tcl surface: its own rows through `tcl_lib_bpf`'s public spec
//! list, and the shipped registry's view of them beside Tcl's rows.

use tcl_dialect::model::SpecSurface;
use tcl_lib_bpf::bpf_command_specs;

#[test]
fn all_bpf_commands_present_and_tagged() {
    let specs = bpf_command_specs();
    assert_eq!(specs.len(), 26);
    let names: Vec<&str> = specs.iter().map(|s| s.name).collect();
    for n in [
        "setint", "seti32", "setu32", "setbuf", "load8", "load16", "load32", "pktlen", "map",
        "map_get", "map_has", "map_set", "accept", "drop", "next", "pass", "tx", "loop", "when",
        "profile", "field", "template", "use", "allow", "deny", "attach",
    ] {
        assert!(names.contains(&n), "missing `{n}`");
    }
    assert!(specs.iter().all(|s| s.surface == Some(SpecSurface::BPF)));
}

#[test]
fn every_bpf_command_carries_a_typed_lowering_descriptor() {
    // The registry is the source of truth for BPF lowering: a BPF-dialect
    // spec without a `bpf_op` descriptor cannot be lowered and must never
    // exist.
    for spec in bpf_command_specs() {
        assert!(
            spec.bpf_op.is_some(),
            "BPF command `{}` has no bpf_op descriptor",
            spec.name
        );
    }
}

#[test]
fn when_has_no_lowering_hook() {
    // The BPF `when` must stay a generic call the front-end re-lowers: it
    // must not carry the F5 `LoweringHookId::When`.
    let specs = bpf_command_specs();
    let when = specs.iter().find(|s| s.name == "when").expect("when spec");
    assert!(when.lowering_hook.is_none());
}

#[test]
fn bpf_verbs_known_in_any_dialect() {
    crate::install_surfaces();
    let reg = tcl_registry::CommandRegistry::build_default();
    assert!(reg.known_in_any_dialect("setint"));
    assert!(reg.known_in_any_dialect("map"));
    assert!(reg.known_in_any_dialect("pktlen"));
}

#[test]
fn selected_descriptor_never_borrows_older_available_hint_rows() {
    crate::install_surfaces();
    let context =
        tcl_registry::model::ingress::resolve_environment("bpf").default_context_registry();
    let selected_hints = |name| {
        tcl_registry::model::assembly::resolve_invocation_in_context(
            context.commands().facts(),
            Some(context.context()),
            name,
            &[],
        )
        .expect("actual selected descriptor")
        .selected_side_effect_hints()
        .len()
    };
    // `next` selects the bpf row, which declares no hints, while the walk
    // still finds the TclOO row's.
    assert_eq!(selected_hints("next"), 0);
    assert!(
        tcl_registry::model::assembly::side_effect_hints_in_context(
            context.commands().facts(),
            Some(context.context()),
            "next",
            None,
        )
        .is_some()
    );
    // `classvariable` has no bpf row: its selected Tcl 9.0 row carries its
    // own hint, borrowed from nowhere.
    assert_eq!(selected_hints("classvariable"), 1);
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let selected = tcl_registry::model::assembly::resolve_invocation_in_context(
        context.commands().facts(),
        Some(context.context()),
        "puts",
        &["message"],
    )
    .expect("actual selected I/O descriptor");
    assert_ne!(selected.selected_side_effect_hints().len(), 0);
}

/// Tcl 9.0.4 has no global `::next`, `::self` or the other method-context
/// words; of the shipped surfaces only BPF-Tcl declares a non-contextual
/// global `next`, so only `::next` is known in some dialect.
#[test]
fn only_bpf_declares_a_rooted_method_context_word() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    for head in [
        "callback",
        "classvariable",
        "link",
        "my",
        "mymethod",
        "next",
        "nextto",
        "self",
    ] {
        let rooted = format!("::{head}");
        assert_eq!(
            registry.known_in_any_dialect(&rooted),
            head == "next",
            "only BPF-Tcl independently declares a non-contextual global {rooted}"
        );
    }
}

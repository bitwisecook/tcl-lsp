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

//! Moved from `tcl-compiler/src/literal_contents.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::literal_contents::*;
use tcl_compiler::var_resolve::BindingIdentity;
use tcl_compiler::var_resolve::ContentsPresence;
use tcl_compiler::var_resolve::ResolveContext;
use tcl_compiler::var_resolve::VariableProofRelocation;
use tcl_compiler::var_resolve::resolve_literal_place;
use tcl_names::place::CellGeneration;
use tcl_registry::CommandRegistry;

fn entry(registry: &CommandRegistry) -> ResolveContext {
    let mut state = ResolveContext::for_function("::worker");
    state.binding_identity = BindingIdentity::Bound;
    state.invocation_dialect = Some(tcl_native_model::InvocationDialect::of_profile(
        registry.profile().unwrap(),
    ));
    state
}

fn values(state: &ResolveContext, registry: &CommandRegistry) -> Option<Vec<String>> {
    let receiver = resolve_literal_place("pattern", state, false, registry.facts());
    match state.literal_contents_alternatives_at(&receiver, registry.facts()) {
        LiteralContentsAlternatives::Closed(contents) => Some(contents.values().to_vec()),
        LiteralContentsAlternatives::Unknown => None,
    }
}

#[test]
fn closed_branch_values_keep_singleton_and_must_value_contracts() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let mut left = entry(registry);
    left.define_literal("pattern", "left", registry.facts());
    let mut right = entry(registry);
    right.define_literal("pattern", "seed", registry.facts());
    left.join(&right);
    assert_eq!(
        values(&left, registry),
        Some(vec!["left".into(), "seed".into()])
    );
    assert_eq!(left.literal_value("pattern", registry.facts()), None);
    let receiver = resolve_literal_place("pattern", &left, false, registry.facts());
    assert_eq!(left.contents_presence(&receiver), ContentsPresence::Defined);
    let mut reverse = right.clone();
    reverse.join(&left);
    assert_eq!(values(&reverse, registry), values(&left, registry));
    left.define_literal("pattern", "replacement", registry.facts());
    assert_eq!(values(&left, registry), Some(vec!["replacement".into()]));
    assert_eq!(
        left.literal_value("pattern", registry.facts()),
        Some("replacement")
    );
}

#[test]
fn opaque_contents_missing_path_and_read_observers_retain_unknown_residual() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let mut known = entry(registry);
    known.define_literal("pattern", "seed", registry.facts());
    let mut missing = known.clone();
    missing.join(&entry(registry));
    assert_eq!(values(&missing, registry), None);
    let mut opaque = known.clone();
    opaque.define_unknown_contents("pattern", registry.facts());
    known.join(&opaque);
    assert_eq!(values(&known, registry), None);
    known.define_literal("pattern", "new", registry.facts());
    known.dynamic_traces = true;
    assert_eq!(values(&known, registry), None);
    known.dynamic_traces = false;
    known.widen();
    assert_eq!(values(&known, registry), None);
}

#[test]
fn different_activation_and_retired_receiver_cannot_share_text_evidence() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let mut left = entry(registry);
    left.define_literal("pattern", "left", registry.facts());
    let mut right = entry(registry);
    right.activation = Some("other-activation".into());
    right.define_literal("pattern", "seed", registry.facts());
    left.join(&right);
    assert_eq!(values(&left, registry), None);
    let mut state = entry(registry);
    state.define_literal("pattern", "old", registry.facts());
    let old = resolve_literal_place("pattern", &state, false, registry.facts());
    state.generations.insert(
        tcl_compiler::var_resolve::cell_key(&old),
        CellGeneration::After(99),
    );
    state.define_literal("pattern", "new", registry.facts());
    assert_eq!(
        state.literal_contents_alternatives_at(&old, registry.facts()),
        LiteralContentsAlternatives::Unknown
    );
    assert_eq!(values(&state, registry), Some(vec!["new".into()]));
}

#[test]
fn bounded_union_withdraws_on_overflow_and_relocates_physical_receivers() {
    // The union's documented bounds (the crate's private
    // `literal_contents::MAX_ALTERNATIVES` and `MAX_TEXT_BYTES`).
    const MAX_ALTERNATIVES: usize = 8;
    const MAX_TEXT_BYTES: usize = 8192;
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let base = entry(registry);
    let mut joined = base.clone();
    joined.define_literal("pattern", "0", registry.facts());
    for number in 1..MAX_ALTERNATIVES {
        let mut branch = base.clone();
        branch.define_literal("pattern", &number.to_string(), registry.facts());
        joined.join(&branch);
    }
    assert_eq!(values(&joined, registry).unwrap().len(), MAX_ALTERNATIVES);
    let mut relocation = VariableProofRelocation::default();
    relocation
        .activations
        .insert(base.activation.clone().unwrap(), "template".into());
    let relocated = joined.relocated(&relocation);
    assert_eq!(values(&relocated, registry), values(&joined, registry));
    let roundtrip = relocated.relocated(&relocation.inverse().unwrap());
    assert_eq!(roundtrip, joined);
    let mut overflow = base.clone();
    overflow.define_literal("pattern", "overflow", registry.facts());
    joined.join(&overflow);
    assert_eq!(values(&joined, registry), None);
    joined.define_literal("pattern", &"x".repeat(MAX_TEXT_BYTES + 1), registry.facts());
    assert_eq!(values(&joined, registry), None);
    assert!(joined.literal_value("pattern", registry.facts()).is_some());
}

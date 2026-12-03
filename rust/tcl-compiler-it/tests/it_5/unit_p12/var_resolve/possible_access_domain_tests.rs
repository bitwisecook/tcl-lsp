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
use tcl_compiler::var_resolve::*;
use tcl_names::place::CellGeneration;
use tcl_names::place::PlaceKind;

#[test]
fn unknown_namespace_binding_retains_only_a_may_storage_domain() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let mut state = ResolveContext::for_function("::top");
    state.invocation_dialect = Some(tcl_native_model::InvocationDialect::of_profile(
        registry.profile().unwrap(),
    ));
    state.widen();
    assert_eq!(
        possible_access_domain("err", &state, registry.facts()),
        PossibleVariableAccessDomain::NamespaceOnly
    );
    assert_eq!(
        resolve_literal_place("err", &state, false, registry.facts()).kind,
        PlaceKind::Unknown
    );
}

#[test]
fn native_read_success_requires_contents_kind_lifetime_and_observer_proofs() {
    crate::install_surfaces();
    for profile in ["tcl8.6", "jim"] {
        let registry = tcl_registry::model::ingress::static_context_for(profile).commands();
        let mut state = ResolveContext::for_function("::p");
        state.invocation_dialect = Some(tcl_native_model::InvocationDialect::of_profile(
            registry.profile().unwrap(),
        ));
        state.bind_unknown_incoming("parameter", registry.facts());
        let parameter = resolve_literal_place("parameter", &state, false, registry.facts());
        assert!(state.read_produces_value(&parameter, registry.facts()));
        let missing = resolve_literal_place("missing", &state, false, registry.facts());
        assert!(!state.read_produces_value(&missing, registry.facts()));
        state.define_literal("a(k)", "VALUE", registry.facts());
        let root = resolve_literal_place("a", &state, false, registry.facts());
        let element = resolve_literal_place("a(k)", &state, false, registry.facts());
        assert_eq!(
            state.read_produces_value(&root, registry.facts()),
            profile == "jim"
        );
        assert!(state.read_produces_value(&element, registry.facts()));
        let mut opaque = state.clone();
        opaque.invocation_dialect = None;
        assert!(!opaque.read_produces_value(&parameter, registry.facts()));
        let mut observed = state.clone();
        observed.trace_registrations.insert(
            trace_key(&parameter),
            vec![(vec![tcl_registry::TraceOperation::Read], "callback".into())],
        );
        assert!(!observed.read_produces_value(&parameter, registry.facts()));
        let mut retired = parameter.clone();
        retired.cell.as_mut().unwrap().generation = CellGeneration::After(999);
        assert!(!state.read_produces_value(&retired, registry.facts()));
        if profile == "jim" {
            state.define_literal("a", "odd", registry.facts());
            assert!(!state.read_produces_value(&element, registry.facts()));
            state.define_literal("a", "other VALUE", registry.facts());
            assert!(!state.read_produces_value(&element, registry.facts()));
        }
    }
}

#[test]
fn proved_tcl_variable_policy_does_not_require_native_compiler_identity() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let mut state = ResolveContext::for_function("::top");
    let mut dialect = tcl_native_model::InvocationDialect::of_profile(registry.profile().unwrap());
    dialect.tcl_version = None;
    assert_eq!(
        dialect.variable_lookup_policy,
        Some(tcl_dialect::VariableLookupPolicy::Tcl)
    );
    state.invocation_dialect = Some(dialect);
    state.widen();
    assert_eq!(
        possible_access_domain("err", &state, registry.facts()),
        PossibleVariableAccessDomain::NamespaceOnly
    );
    assert_eq!(
        resolve_literal_place("err", &state, false, registry.facts()).kind,
        PlaceKind::Unknown
    );
}

#[test]
fn procedure_local_or_unselected_native_engine_does_not_claim_namespace_domain() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    let mut state = ResolveContext::for_function("::p");
    state.invocation_dialect = Some(tcl_native_model::InvocationDialect::of_profile(
        registry.profile().unwrap(),
    ));
    state.widen();
    assert_eq!(
        possible_access_domain("err", &state, registry.facts()),
        PossibleVariableAccessDomain::Any
    );
    assert_eq!(
        possible_access_domain("::err", &state, registry.facts()),
        PossibleVariableAccessDomain::NamespaceOnly
    );
    state.invocation_dialect = None;
    assert_eq!(
        possible_access_domain("::err", &state, registry.facts()),
        PossibleVariableAccessDomain::Any
    );
}
#[test]
fn deferred_namespace_uncertainty_preserves_local_missing_and_formal_ingress() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let mut state = ResolveContext::for_function("::p");
    state.binding_identity = BindingIdentity::Bound;
    state.define_literal("::N::external", "old", registry.facts());
    state.bind_unknown_incoming("parameter", registry.facts());
    state.widen_deferred_namespace_inputs();
    let external = resolve_literal_place("::N::external", &state, false, registry.facts());
    let parameter = resolve_literal_place("parameter", &state, false, registry.facts());
    let missing = resolve_literal_place("missing", &state, false, registry.facts());
    assert_eq!(
        state.contents_presence(&external),
        ContentsPresence::Unknown
    );
    assert_eq!(
        state.contents_presence(&parameter),
        ContentsPresence::Defined
    );
    assert_eq!(state.contents_origin(&parameter), ContentsOrigin::Incoming);
    assert_eq!(
        state.contents_presence(&missing),
        ContentsPresence::Undefined
    );
}
#[test]
fn conditional_store_preserves_only_closed_presence_alternatives() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let mut state = ResolveContext::for_function("::p");
    state.binding_identity = BindingIdentity::Bound;
    state.invocation_dialect = Some(tcl_native_model::InvocationDialect::of_profile(
        registry.profile().unwrap(),
    ));
    let target = resolve_literal_place("x", &state, false, registry.facts());
    assert_eq!(
        state.closed_contents_presence(&target),
        Some(ContentsPresence::Undefined)
    );
    state.record_contents_write(&target, 10, true);
    assert_eq!(
        state.closed_contents_presence(&target),
        Some(ContentsPresence::DefinedOrUndefined)
    );
    assert_eq!(state.contents_presence(&target), ContentsPresence::Unknown);
    assert!(!state.read_produces_value(&target, registry.facts()));
    state.record_contents_write(&target, 20, false);
    assert_eq!(
        state.closed_contents_presence(&target),
        Some(ContentsPresence::Defined)
    );
    state.widen();
    state.record_contents_write(&target, 30, true);
    assert_eq!(state.closed_contents_presence(&target), None);
}

#[test]
fn closed_presence_join_does_not_create_a_must_value_or_survive_opacity() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let mut missing = ResolveContext::for_function("::p");
    missing.binding_identity = BindingIdentity::Bound;
    missing.invocation_dialect = Some(tcl_native_model::InvocationDialect::of_profile(
        registry.profile().unwrap(),
    ));
    let mut defined = missing.clone();
    defined.define_literal("x", "1", registry.facts());
    defined.join(&missing);
    let read = resolve_literal_place("x", &defined, false, registry.facts());
    assert_eq!(defined.contents_presence(&read), ContentsPresence::Unknown);
    assert_eq!(
        defined.closed_contents_presence(&read),
        Some(ContentsPresence::DefinedOrUndefined)
    );
    defined.widen();
    assert_eq!(defined.closed_contents_presence(&read), None);
    missing.bind_unknown_incoming("x", registry.facts());
    let mut assigned = missing.clone();
    assigned.define_literal("x", "2", registry.facts());
    assigned.join(&missing);
    let read = resolve_literal_place("x", &assigned, false, registry.facts());
    assert_eq!(
        assigned.closed_contents_presence(&read),
        Some(ContentsPresence::Defined)
    );
}

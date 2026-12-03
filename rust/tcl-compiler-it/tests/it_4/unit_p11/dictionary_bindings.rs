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

//! Moved from `tcl-compiler/src/dictionary_bindings.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::dictionary_bindings::*;
use tcl_compiler::var_resolve::ContentsPresence;
use tcl_compiler::var_resolve::ResolveContext;
use tcl_compiler::var_resolve::VariableProofRelocation;
use tcl_compiler::var_resolve::resolve_literal_access;
use tcl_registry::CommandRegistry;
use tcl_registry::InvocationArguments;
use tcl_registry::completion::CompletionCode;
use tcl_registry::completion_route::InvocationCompletionRoute;
use tcl_registry::dictionary_scope::DictionaryScopeSelection;
use tcl_registry::dictionary_scope::DictionaryScopeSpec;
fn enter(
    state: &mut ResolveContext,
    spec: DictionaryScopeSpec,
    words: &[&str],
    registry: &CommandRegistry,
) -> DictionaryScopeActivation {
    let dialect = tcl_native_model::InvocationDialect::of_profile(registry.profile().unwrap());
    state.invocation_dialect = Some(dialect);
    let arguments = InvocationArguments::literals(words).with_dialect(dialect);
    let DictionaryScopeSelection::Selected(plan) = spec.select(arguments, 0) else {
        panic!("known scope grammar");
    };
    let DictionaryScopeEntry::Entered(activation) =
        enter_dictionary_scope(state, &plan, arguments, registry.facts(), 10)
    else {
        panic!("defined scope input");
    };
    *activation
}

#[test]
fn update_entry_and_live_writeback_share_physical_binding_owner() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    let mut state = ResolveContext::for_function("::p");
    state.define_literal("d", "key ORIGINAL", registry.facts());
    state.define_literal("missing", "OLD", registry.facts());
    let activation = enter(
        &mut state,
        DictionaryScopeSpec::Update,
        &["d", "key", "v", "absent", "missing", "body"],
        registry,
    );
    assert_eq!(state.literal_value("v", registry.facts()), Some("ORIGINAL"));
    let missing = resolve_literal_access(
        "missing",
        &state,
        false,
        registry.facts(),
        tcl_registry::TraceOperation::Read,
    );
    assert_eq!(
        state.contents_presence(&missing),
        ContentsPresence::Undefined
    );
    state.define_literal("d", "extra KEPT key CHANGED", registry.facts());
    state.define_literal("other", "NEW", registry.facts());
    tcl_compiler::variable_bindings::destroy_literal_binding(&mut state, "v", 15, registry.facts());
    let other = resolve_literal_access(
        "other",
        &state,
        false,
        registry.facts(),
        tcl_registry::TraceOperation::Write,
    );
    state.alias_bindings.insert("v", other);
    assert!(matches!(
        finish_dictionary_scope(
            &mut state,
            &activation,
            InvocationCompletionRoute::Tcl(CompletionCode::Ok),
            registry.facts(),
            20
        ),
        DictionaryScopeFinish::Written(_)
    ));
    assert_eq!(
        state.literal_value("d", registry.facts()),
        Some("extra KEPT key NEW")
    );
}
#[test]
fn with_keeps_original_keys_and_skips_removed_dictionary() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    let mut state = ResolveContext::for_function("::p");
    state.define_literal("d", "x OLD", registry.facts());
    let activation = enter(
        &mut state,
        DictionaryScopeSpec::With,
        &["d", "body"],
        registry,
    );
    state.define_literal("x", "NEW", registry.facts());
    state.define_literal("unmapped", "UNRELATED", registry.facts());
    assert!(matches!(
        finish_dictionary_scope(
            &mut state,
            &activation,
            InvocationCompletionRoute::Tcl(CompletionCode::Error),
            registry.facts(),
            20
        ),
        DictionaryScopeFinish::Written(_)
    ));
    assert_eq!(state.literal_value("d", registry.facts()), Some("x NEW"));
    tcl_compiler::variable_bindings::destroy_literal_binding(&mut state, "d", 30, registry.facts());
    assert_eq!(
        finish_dictionary_scope(
            &mut state,
            &activation,
            InvocationCompletionRoute::Tcl(CompletionCode::Ok),
            registry.facts(),
            40
        ),
        DictionaryScopeFinish::Skipped
    );
}
#[test]
fn jim_retains_missing_update_keys_and_skips_abrupt_with_writeback() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("jim").commands();
    let mut state = ResolveContext::for_function("::p");
    state.define_literal("d", "", registry.facts());
    state.define_literal("v", "OLD", registry.facts());
    let activation = enter(
        &mut state,
        DictionaryScopeSpec::Update,
        &["d", "absent", "v", "body"],
        registry,
    );
    assert_eq!(state.literal_value("v", registry.facts()), Some("OLD"));
    assert!(matches!(
        finish_dictionary_scope(
            &mut state,
            &activation,
            InvocationCompletionRoute::Tcl(CompletionCode::Error),
            registry.facts(),
            20,
        ),
        DictionaryScopeFinish::Written(_)
    ));
    assert_eq!(
        state.literal_value("d", registry.facts()),
        Some("absent OLD")
    );
    state.define_literal("d", "x OLD", registry.facts());
    let activation = enter(
        &mut state,
        DictionaryScopeSpec::With,
        &["d", "body"],
        registry,
    );
    state.define_literal("x", "NEW", registry.facts());
    let route = InvocationCompletionRoute::Tcl(CompletionCode::Error);
    assert_eq!(
        finish_dictionary_scope(&mut state, &activation, route, registry.facts(), 30,),
        DictionaryScopeFinish::Skipped
    );
    assert_eq!(state.literal_value("d", registry.facts()), Some("x OLD"));
}
#[test]
fn scope_keysets_join_and_relocate_without_losing_physical_dependencies() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    let mut state = ResolveContext::for_function("::p");
    state.define_literal("d", "x OLD", registry.facts());
    let activation = enter(
        &mut state,
        DictionaryScopeSpec::With,
        &["d", "body"],
        registry,
    );
    let id = DictionaryScopeId {
        site: tcl_names::command::CommandAllocationSite {
            source: std::sync::Arc::new(tcl_names::origin::SourceOriginId::authored(
                &"dict-body".into(),
            )),
            offset: 10,
        },
        activation: state.activation.clone(),
    };
    state
        .dictionary_scopes
        .insert(id.clone(), std::sync::Arc::new(activation));
    let mut relocation = VariableProofRelocation::default();
    relocation.source_offsets.insert(10, 110);
    let relocated = state.relocated(&relocation);
    assert!(
        relocated
            .dictionary_scopes
            .contains_key(&id.relocated(&relocation))
    );
    assert_eq!(relocated.relocated(&relocation.inverse().unwrap()), state);
    let mut other = state.clone();
    other.dictionary_scopes.clear();
    state.join(&other);
    assert!(state.dictionary_scopes.is_empty());
}

#[test]
fn entry_array_conflict_preserves_only_preceding_mapping_stores() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let mut state = ResolveContext::for_function("::p");
    state.invocation_dialect = Some(tcl_native_model::InvocationDialect::of_profile(
        registry.profile().unwrap(),
    ));
    state.define_literal("d", "first NEW second OTHER", registry.facts());
    state.define_literal("blocked(k)", "OLD", registry.facts());
    let words = ["d", "first", "ok", "second", "blocked", "body"];
    let arguments = InvocationArguments::literals(&words).with_profile(registry.profile());
    let DictionaryScopeSelection::Selected(plan) = DictionaryScopeSpec::Update.select(arguments, 0)
    else {
        panic!("native update grammar");
    };
    assert!(matches!(
        enter_dictionary_scope(&mut state, &plan, arguments, registry.facts(), 10),
        DictionaryScopeEntry::Invalid
    ));
    assert_eq!(state.literal_value("ok", registry.facts()), Some("NEW"));
    assert_eq!(
        state.literal_value("blocked(k)", registry.facts()),
        Some("OLD")
    );
    assert_eq!(state.literal_value("blocked", registry.facts()), None);
}
#[test]
fn source_may_names_do_not_activate_a_known_missing_dictionary() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    for name in ["", "$missing"] {
        let mut state = ResolveContext::for_function("::p");
        let dialect = tcl_native_model::InvocationDialect::of_profile(registry.profile().unwrap());
        state.invocation_dialect = Some(dialect);
        let words = ["with", name, ""];
        let selected = registry.resolve_structured_invocation(
            tcl_registry::InvocationWords::literals("dict", &words).with_dialect(dialect),
            None,
        );
        let schema = selected.resolved().unwrap();
        let phase = schema.authored_dictionary_scope_source_phase().unwrap();
        let arguments = InvocationArguments::literals(&words).with_dialect(dialect);
        let before = state.clone();
        assert_eq!(state, before);
        assert!(matches!(
            enter_dictionary_scope(&mut state, phase.plan(), arguments, registry.facts(), 10),
            DictionaryScopeEntry::Invalid
        ));
        assert_eq!(state, before);
        assert!(state.dictionary_scopes.is_empty());
    }
}

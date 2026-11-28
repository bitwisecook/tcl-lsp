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

//! Source interpretation: origins, derived scripts, lambdas, abrupt completions and imports.

use super::*;

#[test]
fn whole_source_head_cache_preserves_proof_and_invalidates_on_point_changes() {
    let mut bindings = allocation_source("set x 1; set x 2");
    let first = bindings.invocation_unpositioned("set");
    let second = bindings.invocation_unpositioned("set");
    assert_eq!(first, second);
    assert!(Arc::ptr_eq(
        first.lookup_state.as_ref().unwrap(),
        second.lookup_state.as_ref().unwrap()
    ));
    assert_eq!(bindings.unpositioned_projections.0.lock().unwrap().len(), 1);
    let cloned = bindings.clone();
    assert!(cloned.unpositioned_projections.0.lock().unwrap().is_empty());
    assert_eq!(cloned.invocation_unpositioned("set"), first);
    let mut changed = bindings
        .points
        .iter()
        .find(|point| point.dispatch)
        .unwrap()
        .clone();
    changed.state.mark_opaque_binding_mutation();
    bindings.record_point(changed);
    assert!(
        bindings
            .unpositioned_projections
            .0
            .lock()
            .unwrap()
            .is_empty()
    );
    assert!(bindings.invocation_unpositioned("set").unknown);
}

#[test]
fn explicit_availability_phase_is_part_of_retained_point_identity() {
    use tcl_dialect::model::InvocationRealm;
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let source = "set x 1";
    let analyse = |invocation_realm| {
        SourceCommandBindings::analyse_with_options(
            source,
            tcl_lexer::LexerConfig::for_file_grammar(registry.profile().unwrap().grammar),
            registry,
            SourceAnalysisOptions {
                invocation_realm,
                ..SourceAnalysisOptions::default()
            },
        )
    };
    let loader = analyse(InvocationRealm::RuleLoader).invocation_at_source("set", 0);
    let runtime = analyse(InvocationRealm::InterpreterRuntime).invocation_at_source("set", 0);
    assert_eq!(loader.invocation_realm(), Some(InvocationRealm::RuleLoader));
    assert_eq!(
        runtime.invocation_realm(),
        Some(InvocationRealm::InterpreterRuntime)
    );
    assert_ne!(loader.lookup_state, runtime.lookup_state);
    assert_eq!(
        runtime.lookup_command_word("gets").invocation_realm(),
        Some(InvocationRealm::InterpreterRuntime)
    );
    assert!(
        runtime
            .lookup_command_word("gets")
            .proved_target()
            .is_some()
    );
    assert!(
        runtime
            .lookup_command_word("open")
            .proved_target()
            .is_none()
    );
    let mut joined = loader;
    joined.join(&runtime);
    assert_eq!(joined.invocation_realm(), None);
}

#[test]
fn trusted_loader_requires_the_audited_native_engine() {
    use tcl_dialect::model::Family;
    let registry = CommandRegistry::build_default();
    let loader = TrustedPackageLoader {
        required_core_family: Some(Family::Tcl),
        package: "audited".to_owned(),
        version: Some("1.0".to_owned()),
        accepts_any_requested_version: false,
        implementation_id: "audited-implementation".to_owned(),
        command_surface: vec!["::audited::run".to_owned()],
        compiler_hooks: BTreeMap::new(),
        definition_dispatchers: std::collections::BTreeSet::new(),
        optional_command_surface: Vec::new(),
        namespace_exports: BTreeMap::new(),
        optional_namespace_exports: BTreeMap::new(),
        lookup_dependencies: Vec::new(),
        installed_lookup_dependencies: Vec::new(),
        state_dependency_namespaces: Vec::new(),
        modelled_state_variables: Vec::new(),
    };
    for family in [
        Some(Family::Tcl),
        Some(Family::Jim),
        Some(Family::F5Tcl),
        None,
    ] {
        let mut dialect =
            tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6);
        dialect.native_family = family;
        let mut state = ModuleCommandBindings::initial_with_options(
            &registry,
            SourceAnalysisOptions {
                trusted_package_loaders: std::slice::from_ref(&loader),
                invocation_dialect: Some(dialect),
                ..SourceAnalysisOptions::default()
            },
            None,
        );
        apply_package_transition(
            &mut state,
            &tcl_registry::model::binding::PackageTransition::Require {
                package: TransitionSubject::Literal("audited".to_owned()),
                requirements: Vec::new(),
                exact: false,
            },
        );
        assert_eq!(
            state.loaded_provider("audited").is_some(),
            family == Some(Family::Tcl),
            "engine {family:?}"
        );
    }
}

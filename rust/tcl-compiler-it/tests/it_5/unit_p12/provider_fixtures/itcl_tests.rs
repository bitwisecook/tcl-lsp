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

//! Moved from `tcl-compiler/src/provider_fixtures/itcl.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_names::command::BindingKind;
use tcl_registry::definer::DefinitionDispatcher;

fn bindings(source: &str, selected: bool) -> SourceCommandBindings {
    bindings_for(source, selected, "tcl8.6")
}

fn bindings_for(source: &str, selected: bool, environment: &str) -> SourceCommandBindings {
    let registry = tcl_registry::model::ingress::static_context_for(environment).commands();
    let providers = if selected {
        &[crate::unit_support::provider_fixtures::Provider::Itcl][..]
    } else {
        &[][..]
    };
    let entry = crate::unit_support::provider_fixtures::entry(registry, providers);
    SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::for_profile(registry.profile()),
        registry.facts(),
        entry.options(),
    )
}

#[test]
fn itcl_recipe_retains_each_audited_native_engine_and_installed_roster() {
    crate::install_surfaces();
    for environment in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        let registry = tcl_registry::model::ingress::static_context_for(environment).commands();
        let source = "package require Itcl; itcl::class C {}; C named";
        let offset = u32::try_from(source.rfind("C named").unwrap()).unwrap();
        let analysis = bindings_for(source, true, environment);
        let call = analysis.invocation_at_source("C", offset);
        assert_eq!(
            call.nominal_definition_name_result(registry.facts()),
            Some(tcl_registry::definer::DefinitionDispatcher::ItclClass),
            "{environment}"
        );
        assert!(call.proved_class_definition_factory().is_none());
        let entry = crate::unit_support::provider_fixtures::entry(
            registry,
            &[crate::unit_support::provider_fixtures::Provider::Itcl],
        );
        let roster = &entry.trusted_package_loaders[0].command_surface;
        assert_eq!(
            roster.iter().any(|name| name == "::itcl::build-info"),
            environment != "tcl8.6"
        );
        assert!(
            bindings_for(source, false, environment)
                .invocation_at_source("C", offset)
                .nominal_definition_name_result(registry.facts())
                .is_none()
        );
    }
    for environment in ["tcl8.4", "tcl8.5", "jim"] {
        let registry = tcl_registry::model::ingress::static_context_for(environment).commands();
        assert!(
            !tcl_registry::definer::DefinitionDispatcher::ItclClass.native_installation_is_audited(
                tcl_native_model::InvocationDialect::of_profile(registry.profile().unwrap())
            )
        );
    }
}

#[test]
fn native_itcl_installs_its_own_dispatcher_without_object_class_proofs() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    for source in [
        "package require Itcl; itcl::class C {}; C named",
        "package require Itcl; itcl::class C {method status {} {return ok}}; C #auto",
        "package require Itcl; itcl::class C {proc ping {} {return static}}; C ping",
        "package require Itcl; itcl::class C {constructor {} {error stopped}}; C named",
        "package require Itcl; itcl::class C {constructor {} {rename $this {}; return}}; C named",
    ] {
        let offset = u32::try_from(source.rfind("C ").unwrap()).unwrap();
        let bindings = bindings(source, true);
        let call = bindings.invocation_at_source("C", offset);
        assert_eq!(
            call.proved_execution_target().unwrap().kind,
            BindingKind::Command,
            "{source}"
        );
        assert_eq!(
            call.nominal_definition_name_result(registry.facts()),
            Some(DefinitionDispatcher::ItclClass),
            "{source}"
        );
        assert!(call.proved_class_definition_factory().is_none(), "{source}");
    }
}

#[test]
fn itcl_dispatcher_requires_loaded_attested_provider_and_current_dependencies() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    for (source, selected) in [
        ("itcl::class C {}; C named", true),
        ("package require Itcl; itcl::class C {}; C named", false),
        (
            "package require Itcl; rename ::itcl::parser::method ::itcl::parser::saved; proc ::itcl::parser::method args {}; itcl::class C {method status {} {return ok}}; C named",
            true,
        ),
        (
            "rename info saved_info; package require Itcl; itcl::class C {}; C named",
            true,
        ),
        (
            "package require Itcl; oo::define ::itcl::clazz method unknown args {return hijacked}; itcl::class C {}; C named",
            true,
        ),
    ] {
        let offset = u32::try_from(source.rfind("C ").unwrap()).unwrap();
        let bindings = bindings(source, selected);
        assert!(
            bindings
                .invocation_at_source("C", offset)
                .nominal_definition_name_result(registry.facts())
                .is_none(),
            "{source}"
        );
    }
}

#[test]
fn itcl_private_execution_observers_and_unbounded_definitions_decline_installation() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    for definition in [
        "proc observe args {}; trace add execution ::itcl::parser::method enter observe; itcl::class C {method status {} {return ok}}",
        "itcl::class C {method status {} {}; method status {} {}}",
        "itcl::class C {constructor {a(k)} {}}",
        "itcl::class C {variable state [error stopped]}",
        "itcl::class C.Name {}",
    ] {
        let source = format!("package require Itcl; {definition}; C named");
        let offset = u32::try_from(source.rfind("C named").unwrap()).unwrap();
        let bindings = bindings(&source, true);
        assert!(
            bindings
                .invocation_at_source("C", offset)
                .nominal_definition_name_result(registry.facts())
                .is_none(),
            "{source}"
        );
    }
}

#[test]
fn itcl_qualified_class_proc_slot_is_separate_from_instance_name_dispatch() {
    crate::install_surfaces();
    let source = "package require Itcl; namespace eval N {}; itcl::class N::C {proc ping {} {return static}}; N::C::ping";
    let offset = u32::try_from(source.rfind("N::C::ping").unwrap()).unwrap();
    let bindings = bindings(source, true);
    let call = bindings.invocation_at_source("N::C::ping", offset);
    assert!(call.proved_target().is_some(), "{call:?}");
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    assert!(
        call.nominal_definition_name_result(registry.facts())
            .is_none()
    );
}

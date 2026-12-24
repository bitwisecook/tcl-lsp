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

//! Moved from `tcl-unit/src/provider_fixtures.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use crate::unit_support::provider_fixtures::Provider;
use crate::unit_support::provider_fixtures::entry;
use tcl_binding::command_binding::SourceAnalysisEntry;
use tcl_binding::command_binding::ir_facts::ModuleBinding;

#[test]
fn provider_surface_requires_selection_loading_and_an_unchanged_handler() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
    for (provider, package, command, call) in [
        (
            Provider::Tree,
            "struct::tree",
            "::struct::tree",
            "::struct::tree mytree",
        ),
        (
            Provider::Matrix,
            "struct::matrix",
            "::struct::matrix",
            "::struct::matrix mymatrix",
        ),
        (Provider::Tk, "Tk", "::listbox", "listbox .l"),
    ] {
        let selected = entry(registry, &[provider]);
        let source = format!("package require {package}\n{call}");
        let offset = u32::try_from(source.find(call).unwrap()).unwrap();
        let loaded = tcl_binding::command_binding::SourceCommandBindings::analyse_with_options(
            &source,
            config,
            registry.facts(),
            selected.options(),
        );
        assert!(
            loaded
                .invocation_at_source(command, offset)
                .proved_execution_target()
                .is_some_and(|target| target.registry_backed),
            "{source}"
        );
        let unselected = tcl_binding::command_binding::SourceCommandBindings::analyse(
            &source,
            config,
            registry.facts(),
        );
        assert!(
            unselected
                .invocation_at_source(command, offset)
                .proved_execution_target()
                .is_none()
        );
        let unloaded = tcl_binding::command_binding::SourceCommandBindings::analyse_with_options(
            call,
            config,
            registry.facts(),
            selected.options(),
        );
        assert!(
            unloaded
                .invocation_at_source(command, 0)
                .proved_execution_target()
                .is_none()
        );
        let replaced_source =
            format!("package require {package}\nproc {command} args {{return ordinary}}\n{call}");
        let replaced_offset = u32::try_from(replaced_source.rfind(call).unwrap()).unwrap();
        let replaced = tcl_binding::command_binding::SourceCommandBindings::analyse_with_options(
            &replaced_source,
            config,
            registry.facts(),
            selected.options(),
        );
        assert!(
            replaced
                .invocation_at_source(command, replaced_offset)
                .proved_handler_target()
                .is_none_or(|target| !target.registry_backed)
        );
    }
}

#[test]
fn compilation_unit_retains_the_explicit_provider_entry() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let selected = entry(registry, &[Provider::Tree]);
    let source = "package require struct::tree\n::struct::tree mytree\n";
    let cu = tcl_unit::compilation_unit::CompilationUnit::build_with_source_entry(
        source,
        tcl_unit::compilation_unit::UnitBuildOptions {
            registry: registry.facts(),
            defer_top_level: false,
            config: tcl_lexer::LexerConfig::for_profile(registry.profile()),
            dialect: registry.profile(),
            external_call_sites: None,
            declared_commands: None,
        },
        &selected,
    );
    assert_eq!(
        cu.ir_module.source_entry().trusted_package_loaders,
        selected.trusted_package_loaders
    );
    assert_eq!(
        cu.ir_module.source_entry().invocation_dialect,
        selected.invocation_dialect
    );
}

#[test]
fn snit_installed_dependencies_are_checked_after_the_real_loader_replacement() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let selected = entry(registry, &[Provider::Snit]);
    // Tcllib 2.0's loader overwrites this private proc before its first use;
    // the same replacement after loading withdraws the installed recipe.
    let source = "namespace eval ::snit {}; proc ::snit::Comp.Compile args {error PRELOAD-OLD}; package require snit; snit::type ::Counter {method bump {} {return 1}}; Counter create mine";
    let offset = u32::try_from(source.rfind("Counter create").unwrap()).unwrap();
    let bindings = tcl_binding::command_binding::SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::for_profile(registry.profile()),
        registry.facts(),
        selected.options(),
    );
    assert!(
        bindings
            .invocation_at_source("::Counter", offset)
            .nominal_definition_name_result(registry.facts())
            .is_some()
    );
}

#[test]
fn snit_dispatcher_recipe_is_conditional_nominal_and_dependency_guarded() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let selected = entry(registry, &[Provider::Snit]);
    let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
    let declaration = "package require snit\nsnit::type ::Counter {method bump {} {return 1}}\n";
    for (prelude, expected) in [
        ("", true),
        ("proc ::snit::Comp.Compile args {return altered}\n", false),
        ("rename ::snit::Comp.Compile ::snit::oldCompile\n", false),
        ("rename ::set ::oldSet\n", false),
        ("set ::snit::typeTemplate altered\n", false),
        ("proc ::Counter args {return ordinary}\n", false),
        (
            "namespace ensemble configure ::Counter -unknown ::replacement\n",
            false,
        ),
    ] {
        let source = format!("{declaration}{prelude}Counter create mine");
        let offset = u32::try_from(source.rfind("Counter create").unwrap()).unwrap();
        let bindings = tcl_binding::command_binding::SourceCommandBindings::analyse_with_options(
            &source,
            config,
            registry.facts(),
            selected.options(),
        );
        let binding = bindings.invocation_at_source("::Counter", offset);
        assert_eq!(
            binding
                .nominal_definition_name_result(registry.facts())
                .is_some(),
            expected,
            "{source}"
        );
        assert!(
            binding
                .targets
                .iter()
                .all(|target| { target.kind != tcl_names::command::BindingKind::Class })
        );
    }
    let source = format!("{declaration}Counter create mine");
    let offset = u32::try_from(source.rfind("Counter create").unwrap()).unwrap();
    let mut unattested = (*selected).clone();
    std::sync::Arc::make_mut(&mut unattested.trusted_package_loaders)[0]
        .definition_dispatchers
        .clear();
    for supplied in [None, Some(&unattested)] {
        let bindings = tcl_binding::command_binding::SourceCommandBindings::analyse_with_options(
            &source,
            config,
            registry.facts(),
            supplied.map_or_else(Default::default, SourceAnalysisEntry::options),
        );
        assert!(
            bindings
                .invocation_at_source("::Counter", offset)
                .nominal_definition_name_result(registry.facts())
                .is_none()
        );
    }
}

#[test]
fn snit_immediate_definition_callbacks_do_not_receive_dispatcher_receipts() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let selected = entry(registry, &[Provider::Snit]);
    let source = "package require snit\nsnit::type ::Counter {typeconstructor {error BOOM}}\nCounter create mine";
    let offset = u32::try_from(source.rfind("Counter create").unwrap()).unwrap();
    let bindings = tcl_binding::command_binding::SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::for_profile(registry.profile()),
        registry.facts(),
        selected.options(),
    );
    assert!(
        bindings
            .invocation_at_source("::Counter", offset)
            .nominal_definition_name_result(registry.facts())
            .is_none()
    );
}

#[test]
fn snit_shorthand_excludes_actual_declared_and_builtin_type_methods() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let selected = entry(registry, &[Provider::Snit]);
    for (arguments, expected) in [
        ("create mine", true),
        ("%AUTO%", true),
        ("mine", true),
        ("info", false),
        ("destroy", false),
        ("custom", false),
    ] {
        let source = format!(
            "package require snit\nsnit::type ::Counter {{typemethod custom {{}} {{return 3}}}}\nCounter {arguments}"
        );
        let offset = u32::try_from(source.rfind("Counter ").unwrap()).unwrap();
        let bindings = tcl_binding::command_binding::SourceCommandBindings::analyse_with_options(
            &source,
            tcl_lexer::LexerConfig::for_profile(registry.profile()),
            registry.facts(),
            selected.options(),
        );
        assert_eq!(
            bindings
                .invocation_at_source("::Counter", offset)
                .nominal_definition_name_result(registry.facts())
                .is_some(),
            expected,
            "{source}"
        );
    }
}

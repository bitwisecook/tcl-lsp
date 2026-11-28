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

//! Moved from `tcl-compiler/src/command_binding/object_instance.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_compiler::command_binding::*;

#[test]
fn named_instance_navigation_requires_actual_manufacture_and_dispatch() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::find("tcl9.0").unwrap();
    let registry = tcl_registry::CommandRegistry::build_default().project_for_profile(profile);
    for (middle, proved) in [
        ("", true),
        ("set unrelated VALUE; ", true),
        ("oo::objdefine rex class B; ", false),
        ("rename rex gone; ", false),
        ("rename rex {}; proc rex args {return CUSTOM}; ", false),
        ("oo::define C method bark {} {return NEW}; ", false),
    ] {
        let source = format!(
            "oo::class create C {{method bark {{}} {{return WOOF}}}}; oo::class create B {{}}; C create rex; {middle}rex bark"
        );
        let bindings = SourceCommandBindings::analyse_with_options(
            &source,
            tcl_lexer::LexerConfig::from_grammar(profile.grammar),
            &registry,
            SourceAnalysisOptions {
                invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
                native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                    mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        let offset = u32::try_from(source.rfind("rex bark").unwrap()).unwrap();
        let binding = bindings.invocation_at_source("rex", offset);
        assert_eq!(
            binding.named_object_instance_at_dispatch().is_some(),
            proved,
            "{source}"
        );
        assert_eq!(
            binding.named_object_receiver_method_entry().is_some(),
            proved,
            "{source}"
        );
        if let Some((class, entry, _)) = binding.named_object_receiver_method_entry() {
            assert_eq!(class.command, "::C");
            assert_eq!(entry.name(), "bark");
            assert_eq!(entry.body().text.try_text().unwrap(), "return WOOF");
        }
    }
}

#[test]
fn native_visibility_metadata_preserves_the_actual_named_manufacturer() {
    crate::install_surfaces();
    for version in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        let owner = tcl_registry::model::ingress::static_context_for(version);
        let profile = owner.commands().profile().expect("actual native fixture");
        for (prefix, members, exported) in [
            (
                "",
                "method Ping {} {return ORIGINAL}; export Ping",
                Some(true),
            ),
            (
                "",
                "method ping {} {return ORIGINAL}; unexport ping",
                Some(false),
            ),
            (
                "proc ::oo::define::export args {return CUSTOM}; ",
                "method Ping {} {return ORIGINAL}; export Ping",
                None,
            ),
            (
                "proc ::oo::define::unexport args {return CUSTOM}; ",
                "method ping {} {return ORIGINAL}; unexport ping",
                None,
            ),
        ] {
            let method = if members.contains("method Ping") {
                "Ping"
            } else {
                "ping"
            };
            let source =
                format!("{prefix}oo::class create C {{{members}}}; C create obj; obj {method}");
            let bindings = SourceCommandBindings::analyse_with_options(
                &source,
                tcl_lexer::LexerConfig::from_grammar(profile.grammar),
                owner.commands(),
                SourceAnalysisOptions {
                    invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(
                        profile,
                    )),
                    native_compilation:
                        tcl_compiler::environment_ingress::authoring_native_compilation(),
                    ..Default::default()
                },
            );
            let offset = u32::try_from(source.rfind("obj ").unwrap()).unwrap();
            let binding = bindings.invocation_at_source("obj", offset);
            let entry = binding.named_object_receiver_method_entry();
            assert_eq!(
                entry.map(|(_, entry, _)| entry.is_exported()),
                exported,
                "{version}: {source}"
            );
            if let Some((_, entry, _)) = entry {
                assert_eq!(entry.body().text.try_text().unwrap(), "return ORIGINAL");
            }
        }
    }
}

#[test]
fn named_instance_arguments_cannot_reuse_a_retired_receiver() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::find("tcl9.0").unwrap();
    let registry = tcl_registry::CommandRegistry::build_default().project_for_profile(profile);
    for (mutation, proved) in [
        ("return X", true),
        ("oo::objdefine rex class B; return X", false),
        ("rename rex gone; return X", false),
    ] {
        let source = format!(
            "oo::class create C {{method bark {{arg}} {{return WOOF}}}}; oo::class create B {{}}; proc mutate {{}} {{{mutation}}}; C create rex; rex bark [mutate]"
        );
        let bindings = SourceCommandBindings::analyse_with_options(
            &source,
            tcl_lexer::LexerConfig::from_grammar(profile.grammar),
            &registry,
            SourceAnalysisOptions {
                invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
                native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                    mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        let offset = u32::try_from(source.rfind("rex bark").unwrap()).unwrap();
        let binding = bindings.invocation_at_source("rex", offset);
        assert_eq!(
            binding.named_object_receiver_method_entry().is_some(),
            proved,
            "{source}"
        );
    }
}

#[test]
fn inherited_methods_keep_the_declaring_allocation_and_live_base_dependencies() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::find("tcl9.0").unwrap();
    let registry = tcl_registry::CommandRegistry::build_default().project_for_profile(profile);
    for (base, child, middle, owner) in [
        (
            "method ping {} {return BASE}",
            "superclass Base",
            "",
            Some("::Base"),
        ),
        (
            "method ping {} {return BASE}",
            "superclass Base; method ping {} {return CHILD}",
            "",
            Some("::Child"),
        ),
        (
            "method ping {} {return BASE}",
            "superclass Base",
            "oo::define Base method ping {} {return NEW}; ",
            None,
        ),
        (
            "method ping {} {return BASE}",
            "superclass Base",
            "rename Base {}; oo::class create Base {method ping {} {return NEW}}; ",
            None,
        ),
        (
            "constructor {} {oo::objdefine [self] class B}; method ping {} {return BASE}",
            "superclass Base",
            "",
            None,
        ),
        (
            "self method ping {} {return BASE}",
            "superclass Base",
            "",
            None,
        ),
        (
            "method ping {} {return BASE}",
            "superclass Base Base",
            "",
            None,
        ),
    ] {
        let source = format!(
            "oo::class create B {{}}; oo::class create Base {{{base}}}; oo::class create Child {{{child}}}; {middle}Child create rex; rex ping"
        );
        let bindings = SourceCommandBindings::analyse_with_options(
            &source,
            tcl_lexer::LexerConfig::from_grammar(profile.grammar),
            &registry,
            SourceAnalysisOptions {
                invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
                native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                    mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        let offset = u32::try_from(source.rfind("rex ping").unwrap()).unwrap();
        let binding = bindings.invocation_at_source("rex", offset);
        let entry = binding.named_object_receiver_method_entry();
        assert_eq!(
            entry.map(|(_, entry, _)| entry.declaring_class().unwrap().command.as_str()),
            owner,
            "{source}"
        );
        if let Some((receiver, entry, _)) = entry {
            assert_eq!(receiver.command, "::Child");
            assert_eq!(entry.name(), "ping");
            assert!(
                entry
                    .declaring_class()
                    .unwrap()
                    .implementation_allocation
                    .is_some()
            );
        }
    }
}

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

//! Moved from `tcl-compiler/src/command_binding/receiver_self.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceCommandBindings;

use tcl_compiler::command_binding::*;
use tcl_names::variable::VariableExecutionFrame;

fn analyse(source: &str) -> (SourceCommandBindings, tcl_registry::CommandRegistry) {
    analyse_for_profile(source, "tcl8.6")
}

fn analyse_for_profile(
    source: &str,
    dialect: &str,
) -> (SourceCommandBindings, tcl_registry::CommandRegistry) {
    let profile = tcl_dialect::DialectProfile::find(dialect).unwrap();
    let registry = tcl_registry::CommandRegistry::build_default().project_for_profile(profile);
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        registry.facts(),
        SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                ..Default::default()
            },
            ..Default::default()
        },
    );
    (bindings, registry)
}

#[test]
fn actual_method_entry_links_declared_instance_cells_without_shadowing_formals() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let registry = tcl_registry::model::ingress::static_context_for_profile(profile).commands();
    let entry: crate::unit_support::native_entry::CapturedNativeEntry =
        crate::unit_support::native_entry::captured_native_entry(profile);
    for (variables, instance_y) in [
        ("variable x y", true),
        ("variable x y; variable -clear; variable z", false),
    ] {
        let source = format!(
            "oo::class create C {{{variables}; method m {{x}} {{::info exists x; ::info exists y}}}}; C create receiver; receiver m VALUE"
        );
        let bindings = SourceCommandBindings::analyse_with_options(
            &source,
            tcl_lexer::LexerConfig::from_grammar(profile.grammar),
            registry.facts(),
            SourceAnalysisOptions {
                native_entry: Some(&entry),
                invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
                native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                    mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        let offset = u32::try_from(source.find("::info exists y").unwrap()).unwrap();
        let binding = bindings.invocation_at_source("::info", offset);
        let context = &binding.variable_context;
        let x =
            tcl_compiler::var_resolve::resolve_literal_place("x", context, false, registry.facts());
        let y =
            tcl_compiler::var_resolve::resolve_literal_place("y", context, false, registry.facts());
        assert!(matches!(
            x.cell.as_ref().map(|cell| &cell.owner),
            Some(tcl_names::place::CellOwner::Activation(_))
        ));
        assert_eq!(
            context.contents_presence(&x),
            tcl_compiler::var_resolve::ContentsPresence::Defined
        );
        assert_eq!(
            matches!(
                y.cell.as_ref().map(|cell| &cell.owner),
                Some(tcl_names::place::CellOwner::AllocatedInstance(_))
            ),
            instance_y
        );
        assert_eq!(
            context.contents_presence(&y),
            if instance_y {
                tcl_compiler::var_resolve::ContentsPresence::Unknown
            } else {
                tcl_compiler::var_resolve::ContentsPresence::Undefined
            }
        );
    }
}

#[test]
fn declared_receiver_factory_advice_keeps_unknown_execution_separate() {
    crate::install_surfaces();
    let source = "oo::class create D {}; oo::class create C {method obj {} {return [D new]}; method run {} {return [my obj]}}";
    let (bindings, registry) = analyse(source);
    let factory =
        bindings.invocation_at_source("D", u32::try_from(source.find("D new").unwrap()).unwrap());
    assert!(factory.proved_class_definition_factory().is_none());
    assert!(factory.unknown);
    let candidates = factory.class_factory_candidates(registry.facts());
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].command, "::D");
    let dispatch =
        bindings.invocation_at_source("my", u32::try_from(source.find("my obj").unwrap()).unwrap());
    assert!(
        dispatch
            .receiver_self_method_entry(registry.facts())
            .is_none()
    );
    let methods = dispatch.declared_self_method_candidates(registry.facts());
    assert!(methods.iter().any(|entry| entry.name() == "obj"));
    assert!(
        dispatch
            .proved_construction_result(registry.facts())
            .is_none()
    );

    let source = "oo::class create D {}; rename D {}; proc D args {return plain}; oo::class create C {method obj {} {return [D new]}}";
    let (bindings, registry) = analyse(source);
    let factory =
        bindings.invocation_at_source("D", u32::try_from(source.find("D new").unwrap()).unwrap());
    assert_eq!(
        factory.class_factory_candidates(registry.facts()),
        [] as [&tcl_compiler::command_binding::SourceCommandTarget; 0]
    );
}

#[test]
fn captured_dynamic_factory_selector_does_not_borrow_a_written_member() {
    crate::install_surfaces();
    let source = "oo::class create D {}; oo::class create C {method run {} {D new}}";
    let (bindings, registry) = analyse(source);
    let mut factory =
        bindings.invocation_at_source("D", u32::try_from(source.find("D new").unwrap()).unwrap());
    assert_eq!(factory.class_factory_candidates(registry.facts()).len(), 1);
    for target in &mut factory.targets {
        target.prepended.insert(
            0,
            tcl_compiler::registry_invocation::EffectiveInvocationWord::Dynamic,
        );
    }
    assert_eq!(
        factory.class_factory_candidates(registry.facts()),
        [] as [&tcl_compiler::command_binding::SourceCommandTarget; 0]
    );
}

#[test]
fn native_class_delegate_body_preserves_later_original_method_selection() {
    crate::install_surfaces();
    for dialect in ["tcl9.0", "tcl9.1"] {
        let source = "oo::class create ActiveRecord {classmethod find {args} {return FOUND}}; oo::class create Table {superclass ActiveRecord}; Table find foo bar; ActiveRecord find foo bar";
        let (bindings, _) = analyse_for_profile(source, dialect);
        for head in ["Table", "ActiveRecord"] {
            let offset = u32::try_from(source.rfind(&format!("{head} find")).unwrap()).unwrap();
            let binding = bindings.invocation_at_source(head, offset);
            assert!(
                binding.proved_class_definition_factory().is_some(),
                "{dialect}: {head}"
            );
            assert!(
                binding
                    .class_definition_method_entries()
                    .is_some_and(|(_, entries)| entries.contains_key(&(
                        tcl_compiler::command_binding::SourceMethodReceiver::Class,
                        tcl_core_types::NameBytes::from(b"find".as_slice())
                    ))),
                "{dialect}: {head}"
            );
        }
    }
}

#[test]
fn deferred_self_builtin_inventory_has_no_receiving_allocation() {
    crate::install_surfaces();
    for (source, operation) in [
        (
            "oo::class create C {method p {} {my variable x; set x 1}}",
            true,
        ),
        (
            "oo::class create C {method variable args {return NOOP}; method p {} {my variable x; set x 1}}",
            false,
        ),
    ] {
        let (bindings, registry) = analyse(source);
        let offset = u32::try_from(source.find("my variable").unwrap()).unwrap();
        let binding = bindings.invocation_at_source("my", offset);
        let candidate = binding
            .receiver_self_builtin_candidates(registry.facts())
            .expect(source);
        assert_eq!(candidate.operation().is_some(), operation, "{source}");
        assert!(candidate.unknown(), "{source}");
    }
    for source in [
        "my variable x",
        "oo::class create C {method p {} {::my variable x}}",
    ] {
        let (bindings, registry) = analyse(source);
        let offset = u32::try_from(source.find("my variable").unwrap()).unwrap();
        let head = if source.contains("::my") {
            "::my"
        } else {
            "my"
        };
        let offset = if head == "::my" { offset - 2 } else { offset };
        assert!(
            bindings
                .invocation_at_source(head, offset)
                .receiver_self_builtin_candidates(registry.facts())
                .is_none(),
            "{source}"
        );
    }
}

#[test]
fn reached_self_builtin_selection_retains_actual_receiver_and_override() {
    crate::install_surfaces();
    for (extra, builtin) in [("", true), ("method variable args {return NOOP};", false)] {
        let source = format!(
            "oo::class create C {{{extra} method p {{}} {{my variable x; set x 1}}}}; C create rex; rex p"
        );
        let (bindings, registry) = analyse(&source);
        let offset = u32::try_from(source.find("my variable").unwrap()).unwrap();
        let binding = bindings.invocation_at_source("my", offset);
        let candidate = binding
            .receiver_self_builtin_candidates(registry.facts())
            .expect(&source);
        assert_eq!(candidate.operation().is_some(), builtin, "{source}");
        assert!(!candidate.unknown(), "{source}");
    }
}

#[test]
fn original_forward_override_cannot_select_the_stock_receiver_linker() {
    crate::install_surfaces();
    // naming.tcloo.original-forward-registration-prefix
    // docs/design/analysis/name-resolution-proofs/tcloo-original-forward-registration-prefix.md
    for dialect in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        for tail in ["", "; C create receiver; receiver probe"] {
            let source = format!(
                "oo::class create C {{forward variable ::later; method probe {{}} {{my variable x}}}}{tail}"
            );
            let (bindings, registry) = analyse_for_profile(&source, dialect);
            let offset = u32::try_from(source.find("my variable").unwrap()).unwrap();
            let binding = bindings.invocation_at_source("my", offset);
            let candidate = binding
                .receiver_self_builtin_candidates(registry.facts())
                .unwrap();
            assert!(candidate.operation().is_none(), "{dialect}: {tail}");
            if tail.is_empty() {
                assert!(bindings.original_completed_command_world().is_some());
            } else {
                assert!(
                    bindings.original_completed_command_world().is_none(),
                    "unproved forward call supplies neither stock variable links nor Normal"
                );
            }
        }
    }
}

#[test]
fn internal_navigation_requires_the_reached_receiver_after_arguments() {
    crate::install_surfaces();
    for (middle, reached) in [("", true), (" [oo::objdefine rex class B]", false)] {
        let source = format!(
            "oo::class create C {{method Q {{args}} {{return PRIVATE}}; method p {{}} {{my Q{middle}}}}}; oo::class create B {{}}; C create rex; rex p"
        );
        let (bindings, registry) = analyse(&source);
        let offset = u32::try_from(source.find("my Q").unwrap()).unwrap();
        let binding = bindings.invocation_at_source("my", offset);
        let entry = binding.receiver_self_method_entry(registry.facts());
        assert_eq!(entry.is_some(), reached, "{source}");
        if let Some((receiver, entry, _)) = entry {
            assert_eq!(receiver.command, "::C");
            assert_eq!(entry.name(), "Q");
            assert_eq!(entry.body().text.try_text().unwrap(), "return PRIVATE");
        }
    }
    let source = "oo::class create C {method Q {} {return PRIVATE}; method p {} {my Q}}";
    let (bindings, registry) = analyse(source);
    let offset = u32::try_from(source.find("my Q").unwrap()).unwrap();
    assert!(
        bindings
            .invocation_at_source("my", offset)
            .receiver_self_method_entry(registry.facts())
            .is_none()
    );
}

#[test]
fn private_dispatcher_replacement_is_distinct_from_class_dispatch() {
    crate::install_surfaces();
    for mutation in [
        "proc ::oo::Obj12::my args {return REPLACED}; ",
        "namespace eval [info object namespace rex] {proc my args {return REPLACED}}; ",
    ] {
        let source = format!(
            "oo::class create C {{method Q {{}} {{return ORIGINAL}}; method p {{}} {{my Q}}}}; C create rex; {mutation}rex p"
        );
        let (bindings, registry) = analyse(&source);
        let offset = u32::try_from(source.find("my Q").unwrap()).unwrap();
        assert!(
            bindings
                .invocation_at_source("my", offset)
                .receiver_self_method_entry(registry.facts())
                .is_none(),
            "{source}"
        );
    }
}

#[test]
fn own_class_object_methods_select_the_current_table_without_a_delegate() {
    crate::install_surfaces();
    for dialect in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        let source = r"oo::class create C {self {method p\uD800 {} {return A}; method p\uD801 {} {return B}}}; C p\uD800; C p\uD801";
        let (bindings, _) = analyse_for_profile(source, dialect);
        for spelling in [r"p\uD800", r"p\uD801"] {
            let offset = u32::try_from(source.rfind(&format!("C {spelling}")).unwrap()).unwrap();
            let binding = bindings.invocation_at_source("C", offset);
            let (_, entry) = binding.class_definition_method_entry().expect(dialect);
            assert!(!entry.is_native_class_delegate(), "{dialect}: {spelling}");
        }
        for mutation in [
            "oo::objdefine C {method p {} {return OTHER}}",
            "rename C {}; oo::class create C {}",
        ] {
            let source = format!(
                "oo::class create C {{self {{method p {{}} {{return FIRST}}}}}}; C p; {mutation}; C p"
            );
            let (bindings, _) = analyse_for_profile(&source, dialect);
            let before = bindings
                .invocation_at_source("C", u32::try_from(source.find("C p").unwrap()).unwrap());
            assert!(before.class_definition_method_entry().is_some());
            let after = bindings
                .invocation_at_source("C", u32::try_from(source.rfind("C p").unwrap()).unwrap());
            assert!(
                after.class_definition_method_entry().is_none(),
                "{dialect}: {mutation}"
            );
        }
    }
}

#[test]
fn class_object_method_entry_does_not_borrow_instance_variable_links() {
    crate::install_surfaces();
    let source =
        "oo::class create C {variable x; self {method probe {} {::info exists x}}}; C probe";
    let (bindings, registry) = analyse(source);
    let offset = u32::try_from(source.find("::info exists x").unwrap()).unwrap();
    let binding = bindings.invocation_at_source("::info", offset);
    let context = &binding.variable_context;
    let place =
        tcl_compiler::var_resolve::resolve_literal_place("x", context, false, registry.facts());
    assert!(!matches!(
        place.cell.as_ref().map(|cell| &cell.owner),
        Some(tcl_names::place::CellOwner::AllocatedInstance(_))
    ));
    assert!(matches!(
        binding.variable_frame.layout(),
        VariableExecutionFrame::ReceiverMethod { .. }
    ));
}

#[test]
fn class_delegate_body_mutations_withdraw_later_dispatch_proofs() {
    crate::install_surfaces();
    for mutation in [
        "rename ::oo::define::classmethod savedWorker; proc ::oo::define::classmethod args {return OTHER};",
        "oo::define Table classmethod find args {return OTHER};",
        "rename ActiveRecord savedBase; oo::class create ActiveRecord {};",
        "rename oo::class savedFactory; proc oo::class args {return OTHER};",
    ] {
        let source = format!(
            "oo::class create ActiveRecord {{classmethod find {{args}} {{return FOUND}}}}; oo::class create Table {{superclass ActiveRecord}}; {mutation} Table find X; puts AFTER"
        );
        let (bindings, _) = analyse_for_profile(&source, "tcl9.1");
        let offset = u32::try_from(source.rfind("puts AFTER").unwrap()).unwrap();
        let binding = bindings.invocation_at_source("puts", offset);
        assert!(binding.proved_target().is_none(), "{mutation}");
    }
}

#[test]
fn actual_builtin_links_use_allocated_storage_and_survive_method_return() {
    crate::install_surfaces();
    for receiver in ["first", "second"] {
        let source = format!(
            "oo::class create C {{method put {{}} {{my variable x; set x 7}}; method get {{}} {{my variable x; set x}}}}; C create first; C create second; {receiver} put; set answer [{receiver} get]; puts $answer"
        );
        let (bindings, registry) = analyse(&source);
        let offset = u32::try_from(source.rfind("$answer").unwrap()).unwrap();
        let point = bindings.invocation_at_source("puts", offset.saturating_sub(5));
        assert_eq!(
            point
                .variable_context
                .literal_value("answer", registry.facts()),
            Some("7"),
            "{source}"
        );
    }
}

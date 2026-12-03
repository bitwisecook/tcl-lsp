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
use std::sync::Arc;
use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;
use tcl_compiler::command_binding::*;
use tcl_names::origin::ExecutedScriptSource;

#[test]
fn complete_original_arguments_keep_foreign_formals_and_withdraw_partial_arithmetic() {
    crate::install_surfaces();
    for (body, actual, complete) in [
        ("expr {$a + $b}", "1 2", true),
        ("expr {$a + $b}", "abc 2", false),
        ("expr {$a / $b}", "1 0", false),
        ("expr {$a << $b}", "1 -1", false),
        ("expr {$a + [return EARLY]}", "1 2", true),
        ("expr {$a + [return -level 2 EARLY]}", "1 2", false),
        ("unknown_host $a; expr {$a + $b}", "1 2", false),
    ] {
        let source = format!(
            "proc add {{a b}} {{{body}}}; proc f {{}} {{set unused [add {actual}]; puts done}}"
        );
        let (bindings, _) = analyse(&source);
        let offset = u32::try_from(source.find("set unused").unwrap()).unwrap();
        let segment = tcl_source::segment::segment_commands_with_offset_and_config(
            &source[usize::try_from(offset).unwrap()..source.rfind('}').unwrap()],
            offset,
            tcl_lexer::LexerConfig::default(),
        )
        .remove(0);
        let image = tcl_lexer::SourceImage::document(&source);
        let mut tokens = tcl_compiler::command_binding::ir::CommandTokens::from_segmented(
            &image.source_map(),
            tcl_lexer::LexerConfig::default(),
            &segment,
        );
        bindings.stamp_original_tokens(&mut tokens);
        let binding = tokens.source_binding().unwrap();
        assert_eq!(
            binding.original_arguments_complete_normally(&tokens),
            complete,
            "{source}"
        );
        if complete {
            assert!(
                tokens
                    .facts
                    .variable_accesses
                    .iter()
                    .any(|read| read.original_spelling == "$a")
            );
            let mut changed = tokens.clone();
            changed.word_exprs.clear();
            assert!(!binding.original_arguments_complete_normally(&changed));
            assert!(
                !tcl_compiler::command_binding::SourceInvocationBinding::default()
                    .original_arguments_complete_normally(&tokens)
            );
        }
    }
}

#[test]
fn whole_expression_result_replaces_operand_result() {
    crate::install_surfaces();
    let source = "set result [expr {1 + 2}]; set observed $result";
    let (bindings, _) = analyse(source);
    let registry = tcl_registry::CommandRegistry::build_default();
    let after = bindings.invocation_at_source(
        "set",
        u32::try_from(source.find("set observed").unwrap()).unwrap(),
    );
    assert_eq!(
        after
            .variable_context
            .literal_value("result", registry.facts()),
        Some("3")
    );

    let source = "expr {1 + [return DONE]}; set unreachable 1";
    let (bindings, _) = analyse(source);
    assert!(
        bindings
            .invocation_at_source(
                "set",
                u32::try_from(source.find("set unreachable").unwrap()).unwrap(),
            )
            .invocation_site()
            .is_none()
    );
}

#[test]
fn a_control_expression_retains_its_actual_original_operand_mapping() {
    crate::install_surfaces();
    let source = "set a [expr {7+0}]; if {$a == \"hello\"} {set result yes}";
    let (bindings, script) = analyse(source);
    let invocation = u32::try_from(source.find("if ").unwrap()).unwrap();
    let proofs = bindings.expression_preparations_for_script(&script);
    let proof = proofs
        .iter()
        .find(|proof| proof.invocation.offset == invocation)
        .unwrap();
    let (origin, base) = proof.original_expression_mapping().unwrap();
    assert_eq!(origin, &script.origin);
    assert_eq!(
        &source[usize::try_from(base).unwrap()..][..proof.source.text.len()],
        proof.source.text.try_text().unwrap()
    );
    let tcl_compiler::expr_ast::ExprNode::Binary { left, .. } = proof.witness.tree() else {
        panic!("comparison preparation");
    };
    let (variable_origin, variable_site) = proof.original_variable_source(left).unwrap();
    assert_eq!(variable_origin, &script.origin);
    assert_eq!(&source[variable_site.span.as_range()], "$a");
    let reads = bindings.variable_accesses_during_expression_invocation(invocation);
    assert!(reads.iter().any(|read| read.source == variable_site));
    let mut foreign_parent = proof.clone();
    foreign_parent.invocation.source = Arc::new(tcl_names::origin::SourceOriginId::authored(
        &Arc::from("foreign"),
    ));
    assert!(foreign_parent.original_variable_source(left).is_none());
    let mut missing = proof.clone();
    missing.executed_expression = None;
    if missing.source.mapping == tcl_names::origin::ExecutedScriptMapping::Materialised {
        assert!(missing.original_variable_source(left).is_none());
    }
}

#[test]
fn runtime_variable_coercion_follows_the_original_expression_read() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let profile = registry.profile().unwrap();
    let source = "proc f {} {set hay [dict create a b]; expr {\"a\" in $hay}; set after $hay}";
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                ..Default::default()
            },
            ..Default::default()
        },
    );
    let reads = bindings.variable_accesses_during_expression_invocation(
        u32::try_from(source.find("expr").unwrap()).unwrap(),
    );
    let read = reads
        .iter()
        .find(|read| read.original_spelling == "$hay")
        .unwrap();
    for context in read.context_alternatives() {
        let place = tcl_compiler::var_resolve::resolve_substitution_access(
            &read.original_spelling,
            context,
            registry.facts(),
            tcl_registry::TraceOperation::Read,
        );
        assert!(context.read_produces_value(&place, registry.facts()));
        assert_eq!(
            context.contents_representation_at(&place),
            tcl_syntax::value::ValueRepresentation::Dict
        );
    }
    let after = bindings.invocation_at_source(
        "set",
        u32::try_from(source.find("set after").unwrap()).unwrap(),
    );
    let place = tcl_compiler::var_resolve::resolve_literal_access(
        "hay",
        &after.variable_context,
        false,
        registry.facts(),
        tcl_registry::TraceOperation::Read,
    );
    assert_eq!(
        after
            .variable_context
            .literal_contents_at(&place, registry.facts()),
        Some("a b")
    );
    assert_eq!(
        after.variable_context.contents_representation_at(&place),
        tcl_syntax::value::ValueRepresentation::Unknown
    );
}

fn analyse(source: &str) -> (SourceCommandBindings, ExecutedScriptSource) {
    let bindings = SourceCommandBindings::analyse(
        source,
        tcl_lexer::LexerConfig::default(),
        tcl_registry::CommandRegistry::build_default().facts(),
    );
    let script =
        ExecutedScriptSource::contiguous(Arc::clone(bindings.source_origin().unwrap()), source, 0)
            .unwrap();
    (bindings, script)
}

#[test]
fn c84_script_preparation_retains_exact_compiler_visits() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::find("tcl8.4").unwrap();
    let registry = tcl_registry::CommandRegistry::build_default().project_for_profile(profile);
    let source = "set L {a b c}; lindex $L [expr {[llength $L] - 2}]";
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                mode: tcl_registry::native_compilation::NativeCompilationMode::BytecodeObject,
                frame: tcl_registry::native_compilation::NativeCompilationFrame::ScriptCode,
                ..Default::default()
            },
            ..Default::default()
        },
    );
    let script =
        ExecutedScriptSource::contiguous(Arc::clone(bindings.source_origin().unwrap()), source, 0)
            .unwrap();
    let proofs = bindings.expression_preparations_for_script(&script);
    let [proof] = proofs.as_slice() else {
        panic!("{proofs:#?}");
    };
    assert_eq!(proof.witness.compiled_scripts().len(), 1);
    assert!(proof.has_closed_script_compilation());
    assert!(
        proof
            .script_compilation_dependencies()
            .iter()
            .any(|dependency| { dependency.target.command == "::llength" })
    );
    let mut missing = proof.clone();
    missing.script_compilation = None;
    assert!(!missing.has_closed_script_compilation());
}

#[test]
fn reached_literal_expression_retains_its_prepared_tree() {
    crate::install_surfaces();
    let (bindings, script) = analyse("expr {1 + 2}");
    let proofs = bindings.expression_preparations_for_script(&script);
    assert_eq!(proofs.len(), 1);
    assert_eq!(proofs[0].witness.source(), "1 + 2");
    assert_eq!(proofs[0].source.base(), 6);
    assert_eq!(proofs[0].source.origin, script.origin);
}

#[test]
fn evaluated_expression_keeps_derived_origin_and_actual_bytes() {
    crate::install_surfaces();
    let (bindings, script) = analyse("set e {1 + 2}; expr $e");
    let proofs = bindings.expression_preparations_for_script(&script);
    assert_eq!(proofs.len(), 1);
    assert_eq!(proofs[0].witness.source(), "1 + 2");
    assert_ne!(proofs[0].source.origin, script.origin);
    assert_eq!(proofs[0].source.base(), 0);
    assert_eq!(proofs[0].invocation.offset, 15);
}

#[test]
fn rejected_preparation_does_not_record_success_or_later_dispatch() {
    crate::install_surfaces();
    let (bindings, script) = analyse("expr {1 +}; set later 1");
    assert_eq!(
        bindings.expression_preparations_for_script(&script),
        [] as [SourceExpressionPreparation; 0]
    );
    assert!(
        bindings
            .invocation_at("set", "::", 12)
            .proved_execution_target()
            .is_none()
    );
}

#[test]
fn original_expression_read_capture_restores_nested_owner_and_rejects_foreign_frame() {
    crate::install_surfaces();
    let source = "set a [expr {1}]; expr {$a + 1}";
    let (bindings, script) = analyse(source);
    let site = u32::try_from(source.rfind("expr").unwrap()).unwrap();
    let proof = bindings
        .expression_preparations_for_script(&script)
        .into_iter()
        .find(|proof| proof.invocation.offset == site)
        .unwrap();
    let read = bindings
        .variable_accesses_during_expression_invocation(site)
        .into_iter()
        .find(|read| read.original_spelling == "$a")
        .unwrap();
    let mut nested = proof.clone();
    nested.invocation.offset += 1;
    // The retained lexical inventory survives this transient refusal.
    assert!(
        bindings
            .variable_accesses_during_expression_invocation(site)
            .iter()
            .any(|retained| retained.source == read.source)
    );
}

fn assert_replaced_expression_target(
    binding: &tcl_compiler::command_binding::SourceInvocationBinding,
    source: &str,
) {
    let target = binding
        .proved_execution_target()
        .expect("actual after-load replacement");
    eprintln!(
        "G4_REPLACED_TARGET kind={:?} registry_backed={} allocation={} authored_match={}",
        target.kind,
        target.registry_backed,
        target.implementation_allocation.is_some(),
        target.matches_authored_implementation(
            source,
            u32::try_from(source.rfind("proc expr").unwrap()).unwrap()
        ),
    );
    assert_eq!(
        binding.runtime_reachability(),
        tcl_compiler::command_binding::SourceRuntimeReachability::Reached
    );
    assert_eq!(target.command, "::expr");
    assert_eq!(target.kind, tcl_names::command::BindingKind::Proc);
    assert!(!target.registry_backed);
    assert!(target.matches_authored_implementation(
        source,
        u32::try_from(source.rfind("proc expr").unwrap()).unwrap()
    ));
}

#[test]
fn scoped_nested_normalisation_keeps_original_world_frame_and_source() {
    crate::install_surfaces();
    // #2427: a bare undefined command no longer widens the command table; an autoload index entry in view keeps this device unbounded.
    let expression = "expr {[expr {$x * 2}]}";
    for profile_name in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let owner = tcl_registry::model::ingress::static_context_for(profile_name);
        let registry = owner.commands();
        let profile = registry.profile().unwrap();
        let config = tcl_lexer::LexerConfig::from_grammar(profile.grammar);
        for (suffix, allowed) in [
            ("", true),
            (
                "; set ::auto_index(unknown_future_entry) {source lib.tcl}; unknown_future_entry",
                false,
            ),
            ("; trace add execution expr enter callback", false),
            (
                "; rename expr saved; proc expr args {return changed}",
                false,
            ),
        ] {
            let source = format!("proc f {{x}} {{{expression}}}{suffix}");
            let offset = u32::try_from(source.find(expression).unwrap()).unwrap();
            let bindings = SourceCommandBindings::analyse_with_options(
                &source,
                config,
                registry.facts(),
                tcl_compiler::command_binding::SourceAnalysisOptions {
                    invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(
                        profile,
                    )),
                    native_compilation:
                        tcl_compiler::environment_ingress::authoring_native_compilation(),
                    ..Default::default()
                },
            );
            let command = tcl_source::segment::segment_commands_with_offset_and_config(
                expression, offset, config,
            )
            .remove(0);
            let mut tokens = tcl_compiler::command_binding::ir::CommandTokens::from_segmented(
                &tcl_lexer::SourceImage::document(&source).source_map(),
                config,
                &command,
            );
            bindings.stamp_original_tokens(&mut tokens);
            let binding = tokens.source_binding().unwrap();
            if allowed {
                assert_eq!(
                    binding
                        .proved_execution_target()
                        .map(|target| target.command.as_str()),
                    Some("::expr")
                );
                assert_eq!(
                    binding.runtime_reachability(),
                    tcl_compiler::command_binding::SourceRuntimeReachability::Reached
                );
            } else if suffix == "; rename expr saved; proc expr args {return changed}" {
                assert_replaced_expression_target(binding, &source);
            } else {
                assert!(binding.proved_execution_target().is_none());
            }
        }
    }
}

#[test]
fn selected_nested_normalisation_projects_actual_operand_and_command_source() {
    crate::install_surfaces();
    // #2427: a bare undefined command no longer widens the command table; an autoload index entry in view keeps this device unbounded.
    let expression = "expr {  [expr {$x * 2}]  }";
    for profile_name in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let owner = tcl_registry::model::ingress::static_context_for(profile_name);
        let registry = owner.commands();
        let profile = registry.profile().unwrap();
        let config = tcl_lexer::LexerConfig::from_grammar(profile.grammar);
        for (suffix, allowed) in [
            ("", true),
            (
                "; set ::auto_index(unknown_future_entry) {source lib.tcl}; unknown_future_entry",
                false,
            ),
            ("; trace add execution expr enter callback", false),
            (
                "; rename expr saved; proc expr args {return changed}",
                false,
            ),
        ] {
            let source = format!("proc f {{x}} {{{expression}}}{suffix}");
            let offset = u32::try_from(source.find(expression).unwrap()).unwrap();
            let bindings = SourceCommandBindings::analyse_with_options(
                &source,
                config,
                registry.facts(),
                tcl_compiler::command_binding::SourceAnalysisOptions {
                    invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(
                        profile,
                    )),
                    native_compilation:
                        tcl_compiler::environment_ingress::authoring_native_compilation(),
                    ..Default::default()
                },
            );
            let command = tcl_source::segment::segment_commands_with_offset_and_config(
                expression, offset, config,
            )
            .remove(0);
            let mut tokens = tcl_compiler::command_binding::ir::CommandTokens::from_segmented(
                &tcl_lexer::SourceImage::document(&source).source_map(),
                config,
                &command,
            );
            bindings.stamp_original_tokens(&mut tokens);
            let binding = tokens.source_binding().unwrap();
            if allowed {
                assert_eq!(
                    binding
                        .proved_execution_target()
                        .map(|target| target.command.as_str()),
                    Some("::expr")
                );
                assert_eq!(
                    binding.runtime_reachability(),
                    tcl_compiler::command_binding::SourceRuntimeReachability::Reached
                );
            } else if suffix == "; rename expr saved; proc expr args {return changed}" {
                assert_replaced_expression_target(binding, &source);
            } else {
                assert!(binding.proved_execution_target().is_none());
            }
        }
    }
}
#[test]
fn conditional_expression_categories_require_closed_lookup_but_keep_may_tree() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let registry = tcl_registry::model::ingress::static_context_for_profile(profile).commands();
    let config = tcl_lexer::LexerConfig::for_profile(Some(profile));
    let source = "expr {3.5}";
    let bindings = tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
        source,
        config,
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            ..Default::default()
        },
    );
    let image = tcl_lexer::SourceImage::document(source);
    let segment =
        tcl_source::segment::segment_commands_image_with_offset_and_config(&image, 0, config)
            .unwrap()
            .remove(0);
    let mut tokens = tcl_compiler::command_binding::ir::CommandTokens::from_segmented(
        &image.source_map(),
        config,
        &segment,
    );
    bindings.stamp_original_tokens(&mut tokens);
    let binding = tokens.source_binding().unwrap();
    assert!(binding.original_normal_result(&tokens).is_none());
}

#[test]
fn evaluated_expression_source_cannot_replace_original_advisory_owner() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::find("tcl8.4").unwrap();
    let registry = tcl_registry::model::ingress::static_context_for_profile(profile).commands();
    let config = tcl_lexer::LexerConfig::for_profile(Some(profile));
    let source = "expr 3.5";
    let bindings = tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
        source,
        config,
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            ..Default::default()
        },
    );
    let image = tcl_lexer::SourceImage::document(source);
    let segment =
        tcl_source::segment::segment_commands_image_with_offset_and_config(&image, 0, config)
            .unwrap()
            .remove(0);
    let mut tokens = tcl_compiler::command_binding::ir::CommandTokens::from_segmented(
        &image.source_map(),
        config,
        &segment,
    );
    bindings.stamp_original_tokens(&mut tokens);
    let binding = tokens.source_binding().unwrap();
    assert!(binding.original_normal_result(&tokens).is_none());
}

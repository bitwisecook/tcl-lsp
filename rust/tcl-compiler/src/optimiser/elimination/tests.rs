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

use crate::interprocedural::test_body_identity::fixture_id;

use super::*;

use tcl_registry::CommandRegistry;

use crate::interprocedural::InterproceduralAnalysis;

fn registry() -> CommandRegistry {
    CommandRegistry::build_default().project_for_profile(
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    )
}

fn run_pass(source: &str) -> Vec<Optimisation> {
    let registry = registry();
    let cu = CompilationUnit::build_for(source, &registry, false);
    let mut ctx = super::super::manager::build_pass_context(
        &cu,
        &registry,
        Some(tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()),
    );
    run(&mut ctx, &cu);
    ctx.optimisations
}

#[test]
fn original_global_alias_scan_retains_literal_target_and_command_identity() {
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Conditional source startup names are independent of Native cell identity.
    let registry = std::sync::Arc::new(
        CommandRegistry::build_default()
            .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap()),
    );
    let context = tcl_registry::model::ingress::static_context_for("tcl9.0")
        .with_command_store(std::sync::Arc::clone(&registry));
    for (source, expected) in [
        (
            "proc p {} {global argc {$argv} {scalar(open} ::other::argc}",
            vec!["argc", "$argv", "scalar(open"],
        ),
        ("proc global args {}; proc p {} {global argc}", vec![]),
        ("rename global moved; proc p {} {moved argc}", vec!["argc"]),
        (
            "interp alias {} link {} global argc; proc p {} {link}",
            vec!["argc"],
        ),
        (
            "rename global moved; proc global args {}; proc p {} {global argc}",
            vec![],
        ),
    ] {
        let compilation = CompilationUnit::build_for(source, &registry, false);
        let function = compilation.function("::p").unwrap();
        let names = scan_global_scope_aliases_with_metadata_context(
            &function.cfg,
            &registry,
            Some((&context).into()),
        );
        assert_eq!(
            names,
            expected.into_iter().map(str::to_owned).collect(),
            "{source}"
        );
    }
}

#[test]
fn original_alias_scans_refuse_unavailable_and_foreign_metadata() {
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let mut registry = CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    registry.insert(tcl_registry::CommandSpec {
        name: "gated-global",
        surface: registry.get("dict").unwrap().surface,
        ..registry.get("global").unwrap().clone()
    });
    let registry = std::sync::Arc::new(registry);
    let compilation = CompilationUnit::build_for("proc p {} {gated-global argc}", &registry, false);
    let function = compilation.function("::p").unwrap();
    for (environment, available) in [("tcl8.4", false), ("tcl9.0", true)] {
        let context = tcl_registry::model::ingress::static_context_for(environment)
            .with_command_store(std::sync::Arc::clone(&registry));
        let metadata = Some((&context).into());
        assert_eq!(
            scan_scope_aliases_with_metadata_context(&function.cfg, &registry, metadata)
                .contains("argc"),
            available,
            "{environment}"
        );
        assert_eq!(
            scan_global_scope_aliases_with_metadata_context(&function.cfg, &registry, metadata)
                .contains("argc"),
            available,
            "{environment}"
        );
    }
    assert!(
        scan_global_scope_aliases_with_metadata_context(&function.cfg, &registry, None).is_empty()
    );
    let foreign = tcl_registry::model::ingress::static_context_for("tcl9.0");
    assert!(
        scan_scope_aliases_with_metadata_context(&function.cfg, &registry, Some(foreign.into()))
            .is_empty()
    );
}

/// The hidden-read scan keeps only what the SSA does not record:
/// an existence read, a `VarRead` role and a
/// nested cell update in a statement's words, or in a `return` word, are
/// uses of the version they read — on the statement itself or on its
/// word effects, the definition point the lowering pairs with it — so
/// they leave the scan; a braced `expr` body in an `incr` amount,
/// which nothing records, stays.
#[test]
fn hidden_reads_are_what_the_ssa_does_not_record() {
    let reg = registry();
    for (src, expected) in [
        (
            "proc p {} {set x 1; puts [info exists x]}",
            Vec::<&str>::new(),
        ),
        (
            "proc p {} {set x 1; set y [info exists x]; return $y}",
            vec![],
        ),
        (
            "proc p {j} {set i 0; lappend r [incr i $j]; return $r}",
            vec![],
        ),
        (
            "proc p {} {set x 1; set y [string length [set x]]; return $y}",
            vec![],
        ),
        ("proc p {} {set x 1; return [info exists x]}", vec![]),
        ("proc p {} {set n 1; set a [incr n]; return $a}", vec![]),
        ("proc p {} {set n 1; return [incr n]}", vec![]),
        (
            "proc p {w} {set i 0; incr i [expr {$w}]; return $i}",
            vec!["w"],
        ),
    ] {
        let cu = CompilationUnit::build_for(src, &reg, false);
        let fu = cu.function("::p").expect("procedure analysed");
        let mut got: Vec<String> = collect_rmw_hidden_reads(fu, &reg).into_iter().collect();
        got.sort();
        assert_eq!(got, expected, "{src}");
    }
}

// internal helper tests

/// Deep analytical expressions remain stack-safe; source substitutions
/// without original receipts remain uncertain even under a pure name label.
#[test]
fn deeply_nested_side_effect_walks_survive() {
    let reg = registry();
    let original = crate::lowering::lower_to_ir("proc a {} {}", &reg);
    let interproc_pure = [fixture_id(&original.procedures, "::a")]
        .into_iter()
        .collect();
    let purity = PurityCtx {
        registry: Some(&reg),
        interproc_pure: &interproc_pure,
        config: tcl_lexer::LexerConfig::default(),
        metadata: None,
        module: None,
    };
    let effect = EffectCtx {
        purity,
        source_tokens: None,
    };
    let mut deep = "x".to_owned();
    for _ in 0..3000 {
        deep = format!("[a {deep}]");
    }
    assert!(word_has_observable_side_effect(&deep, effect));
    let mut node = ExprNode::Literal {
        text: "1".into(),
        start: 0,
        end: 1,
    };
    for _ in 0..3000 {
        node = ExprNode::Unary {
            op: crate::expr_ast::UnaryOp::Not,
            operand: Box::new(node),
        };
    }
    assert!(expr_has_observable_side_effect(&node, effect, 0));
}

#[test]
fn original_completion_deletion_consumer_uses_same_module_and_header() {
    // naming.interprocedural.original-procedure-completion-source-context
    // docs/design/analysis/name-resolution-proofs/interprocedural-original-procedure-completion-source-context.md
    // The call no-error consumer only. SCCP existence, observers, purity
    // and source edit permission are independently required for deletion.
    let source = "proc leaf {x} {return $x}; set unused [leaf VALUE]";
    let (context, unit) = crate::interprocedural::logical_completion_unit(source, "tcl8.6");
    let profile = unit.ir_module.dialect_profile;
    let unit = unit.with_interprocedural(context.commands(), profile);
    let interproc = unit.interproc.as_ref().unwrap();
    assert!(
        interproc
            .procedures
            .get(&fixture_id(&interproc.procedures, "::leaf"))
            .expect("authored fixture body")
            .pure
    );
    assert!(
        interproc
            .procedures
            .get(&fixture_id(&interproc.procedures, "::leaf"))
            .expect("authored fixture body")
            .completes
    );
    let statement = unit
        .top_level
        .cfg
        .blocks
        .values()
        .flat_map(|block| &block.statements)
        .find(|statement| {
            matches!(statement,
                Statement::AssignValue { name, .. } if name == "unused")
        })
        .unwrap();
    let mut ctx = PassContext::new(source, interproc.clone());
    ctx.registry = Some(context.commands());
    ctx.command_mutations = unit.command_mutations.clone();
    ctx.ir_module = Some(&unit.ir_module);
    assert!(RaiseProof::new(&ctx, &unit.top_level, None, true).calls_complete(statement));
    let mut changed = unit.ir_module.clone();
    {
        let id = fixture_id(&changed.procedures, "::leaf");
        changed.procedures.get_mut(&id)
    }
    .unwrap()
    .params_raw = "{x DEFAULT}".into();
    ctx.ir_module = Some(&changed);
    assert!(!RaiseProof::new(&ctx, &unit.top_level, None, true).calls_complete(statement));
    ctx.ir_module = None;
    assert!(!RaiseProof::new(&ctx, &unit.top_level, None, true).calls_complete(statement));
    ctx.ir_module = Some(&unit.ir_module);
    let foreign =
        tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry();
    ctx.registry = Some(foreign.commands());
    assert!(!RaiseProof::new(&ctx, &unit.top_level, None, true).calls_complete(statement));
}

#[test]
fn resolved_store_observer_advice_preserves_literal_sigil_and_scalar_names() {
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // This is the store-observer suppression gate, not a current Native
    // trace, reaching cell, SSA use or deletion proof.
    let mut context = PassContext::new("", InterproceduralAnalysis::default());
    let traced = ["counter".to_owned(), "café".to_owned()]
        .into_iter()
        .collect();
    assert!(dead_store_name_observed(
        &context,
        "counter",
        Some(&traced),
        true,
        &[]
    ));
    assert!(!dead_store_name_observed(
        &context,
        "$counter",
        Some(&traced),
        true,
        &[]
    ));
    assert!(!dead_store_name_observed(
        &context,
        "café(open",
        Some(&traced),
        true,
        &[]
    ));
    assert!(dead_store_name_observed(
        &context,
        "café(key)",
        Some(&traced),
        true,
        &[]
    ));
    context.cross_event_vars.insert("$counter".into());
    assert!(dead_store_name_observed(
        &context,
        "$counter(key)",
        None,
        true,
        &[]
    ));
    assert!(!dead_store_name_observed(
        &context,
        "counter",
        None,
        true,
        &[]
    ));
}

#[test]
fn unreachable_blocks_empty_when_all_executable() {
    let cu = CompilationUnit::build_for("set x 1", &registry(), false);
    let unreach = unreachable_blocks(&cu.top_level.cfg, &cu.top_level.sccp);
    assert_eq!(unreach.len(), 0);
}

// end-to-end tests

#[test]
fn opaque_native_reads_keep_named_stores_live_without_synthetic_uses() {
    let registry = registry();
    let mut unit = CompilationUnit::build_for("set retained VALUE", &registry, false);
    let function = &mut unit.top_level;
    let native = crate::ir::native_call_for_test(b"opaque \xff");
    function
        .cfg
        .blocks
        .get_mut(&function.cfg.entry)
        .unwrap()
        .statements
        .push(native);
    let mut context = PassContext::new(&unit.source, InterproceduralAnalysis::default());
    context.registry = Some(&registry);
    assert!(dead_store_observation_unbounded(&context, &unit.top_level));
    assert!(unit.top_level.dynamic_barrier_blocks_value_motion());
    run(&mut context, &unit);
    assert!(!context.optimisations.iter().any(|optimisation| {
        matches!(
            optimisation.code,
            DiagCode::O108 | DiagCode::O109 | DiagCode::O126
        )
    }));
}

/// Like [`run_pass`] but with `ctx.ir_module` wired the way the
/// production entry points wire it, so the whole-module variable-trace
/// facts reach the O109 / O126 gate.
fn run_pass_with_module(source: &str) -> Vec<Optimisation> {
    let cu = CompilationUnit::build_for(source, &registry(), false);
    let mut ctx = PassContext::new(&cu.source, InterproceduralAnalysis::default());
    ctx.ir_module = Some(&cu.ir_module);
    run(&mut ctx, &cu);
    ctx.optimisations
}

fn original_fixture_set_store_span(source: &str) -> tcl_lexer::Span {
    let registry = registry();
    let unit = CompilationUnit::build_for(source, &registry, false);
    let procedure = unit.ir_module.procedures.values().next().unwrap();
    let statement = procedure.body.statements.first().unwrap();
    assert!(matches!(statement, Statement::AssignConst { name, .. } if name == "x"));
    let mut ctx = PassContext::new(source, InterproceduralAnalysis::default());
    ctx.registry = Some(&registry);
    ctx.ir_module = Some(&unit.ir_module);
    let span = original_statement_rewrite_span(&ctx, statement.span()).unwrap();
    assert_eq!(source.get(span.as_range()), Some("set x 1"));
    span
}
#[test]
fn actual_jim_raise_proof_cannot_use_raw_logical_assistance() {
    // naming.optimisation.original-source-purpose
    // docs/design/analysis/name-resolution-proofs/optimisation-original-source-purpose.md
    let source = "set value VALUE; set copy $value";
    // Actual software Vm entry; no external Jim/provider execution.
    let environment = tcl_registry::model::ingress::resolve_environment("jimtcl");
    let profile = environment.unit_profile();
    let context = environment.default_context_registry();
    let registry = context.commands();
    let (_owner, captured) = crate::environment_ingress::captured_native_entry_with_owner(profile);
    assert!(captured.command_name_policy().is_none());
    let entry = crate::command_binding::SourceAnalysisEntry {
        native_entry: Some(std::sync::Arc::new(captured)),
        invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
        native_compilation: crate::environment_ingress::authoring_native_compilation(),
        ..Default::default()
    };
    let native = crate::compilation_unit::CompilationUnit::build_with_context_registry(
        source,
        crate::compilation_unit::UnitBuildOptions {
            registry,
            defer_top_level: false,
            config: tcl_lexer::LexerConfig::for_file_grammar(environment.grammar()),
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        Some(&entry),
        std::sync::Arc::clone(&context),
    );
    let metadata = crate::registry_invocation::InvocationMetadataContext::for_module(
        registry,
        &native.ir_module,
    )
    .unwrap();
    assert!(metadata.permits_logical_source_names());
    assert_eq!(
        native
            .ir_module
            .original_invocation_source_purpose(registry, metadata),
        Some(crate::command_binding::OriginalInvocationSourcePurpose::Execution)
    );
    let mut context_native = PassContext::new(&native.source, InterproceduralAnalysis::default());
    context_native.registry = Some(registry);
    context_native.ir_module = Some(&native.ir_module);
    let proof = RaiseProof::new(&context_native, &native.top_level, None, true);
    assert!(proof.metadata_available);
    assert!(!proof.logical_source_assistance);
    // Same assistance input, independently retained Logical source driver.
    let input = metadata.source_analysis_input().unwrap();
    let logical_entry =
        crate::command_binding::SourceAnalysisEntry::for_logical_source(input).unwrap();
    let logical = crate::compilation_unit::CompilationUnit::build_with_context_registry(
        source,
        crate::compilation_unit::UnitBuildOptions {
            registry,
            defer_top_level: false,
            config: input.lexer_config(),
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        Some(&logical_entry),
        std::sync::Arc::clone(&context),
    );
    let mut context_logical = PassContext::new(&logical.source, InterproceduralAnalysis::default());
    context_logical.registry = Some(registry);
    context_logical.ir_module = Some(&logical.ir_module);
    let proof = RaiseProof::new(&context_logical, &logical.top_level, None, true);
    assert!(proof.metadata_available);
    assert!(proof.logical_source_assistance);
    context_logical.ir_module = None;
    let proof = RaiseProof::new(&context_logical, &logical.top_level, None, true);
    assert!(!proof.logical_source_assistance);
}
#[test]
fn literal_increment_target_uses_source_definition_not_reference_spelling() {
    let source = "set {$x} 1; incr {$x}; set x 2; incr x";
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let input = crate::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(&context),
        config,
    );
    let entry = crate::command_binding::SourceAnalysisEntry::for_logical_source(&input).unwrap();
    let unit = CompilationUnit::build_with_analysis_input(
        source,
        crate::compilation_unit::UnitBuildOptions {
            registry: context.commands(),
            config,
            dialect: Some(profile),
            defer_top_level: false,
            external_call_sites: None,
            declared_commands: None,
        },
        Some(&entry),
        &input,
    );
    let mut ctx = PassContext::new(source, InterproceduralAnalysis::default());
    ctx.registry = Some(context.commands());
    ctx.ir_module = Some(&unit.ir_module);
    let mut targets = Vec::new();
    {
        let proof = RaiseProof::new(&ctx, &unit.top_level, None, true).with_source_unit(&unit);
        for (block, body) in &unit.top_level.cfg.blocks {
            for (index, statement) in body.statements.iter().enumerate() {
                if matches!(statement, Statement::Incr { .. }) {
                    targets.push(proof.original_incr_target(*block, index).unwrap());
                }
            }
        }
    }
    assert_eq!(targets.len(), 2);
    assert_ne!(targets[0].0, targets[1].0);
    assert!(targets.iter().any(|(_, name)| name == b"$x"));
    assert!(targets.iter().any(|(_, name)| name == b"x"));
    ctx.source = "foreign source";
    assert!(
        RaiseProof::new(&ctx, &unit.top_level, None, true)
            .with_source_unit(&unit)
            .source_unit
            .is_none()
    );
    ctx.source = source;
    let mut wrong = config;
    wrong.strict_quoting = !wrong.strict_quoting;
    ctx.source_lexer_config = Some(wrong);
    assert!(
        RaiseProof::new(&ctx, &unit.top_level, None, true)
            .with_source_unit(&unit)
            .source_unit
            .is_none()
    );
}

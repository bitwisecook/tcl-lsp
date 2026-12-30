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

//! Moved from `rust/tcl-unit/src/cfg_builder/execution_regions.rs`'s `tests` module (item 264a, package P08).

#![allow(unused_imports)]
pub(crate) use super::*;
pub(crate) use tcl_binding::command_binding::cfg::Terminator;
pub(crate) use tcl_binding::command_binding::ir::CommandTokens;
pub(crate) use tcl_binding::command_binding::ir::Script;
pub(crate) use tcl_binding::command_binding::ir::Statement;
pub(crate) use tcl_binding::command_binding::ir::SyntheticMarker;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
pub(crate) use tcl_binding::execution_region::{
    EvaluatedBodyRegion, RegionRepetition, RegionSelection, RegionTarget,
};
pub(crate) use tcl_source::words::SourceSite;
pub(crate) use tcl_source::words::WordExpr;

mod tests {

    use crate::body_identity::fixture_id;

    use super::*;
    use tcl_binding::execution_region::RegionSelection;
    use tcl_lowering::ssa::build_ssa;
    use tcl_registry::CommandRegistry;

    fn caller_body(
        source: &str,
        registry: &CommandRegistry,
    ) -> crate::unit_support::native_entry::RetainedNativeFixture<Script> {
        let profile = registry.profile().expect("native caller fixture profile");
        let entry: crate::unit_support::native_entry::CapturedNativeEntry =
            crate::unit_support::native_entry::captured_native_entry(profile);
        let mut lowerer =
            tcl_lowering::lowering::Lowerer::new(registry.facts()).with_dialect(Some(profile));
        lowerer.set_source_analysis_options(tcl_binding::command_binding::SourceAnalysisOptions {
            native_entry: Some(&entry),
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_model::environment_ingress::authoring_native_compilation(),
            ..Default::default()
        });
        let mut module = tcl_lowering::lowering::lower_to_ir_with(
            lowerer,
            &format!("proc p {{}} {{{source}}}; p"),
        );
        let id = fixture_id(&module.procedures, "::p");
        let body = module
            .procedures
            .remove(&id)
            .expect("real procedure caller frame")
            .body;
        entry.retain(body)
    }

    fn read_versions(ssa: &tcl_lowering::ssa::SsaFunction, name: &str) -> Vec<u32> {
        let mut versions = Vec::new();
        for (block, body) in &ssa.blocks {
            for (index, statement) in body.statements.iter().enumerate() {
                let (Statement::Call { tokens, .. } | Statement::Barrier { tokens, .. }) =
                    &statement.statement
                else {
                    continue;
                };
                if !tokens.as_ref().is_some_and(|tokens| {
                    tokens.argv_texts.first().is_some_and(|head| head == "puts")
                }) {
                    continue;
                }
                let Some(symbol) = ssa.var_symbol_at(*block, index, name) else {
                    continue;
                };
                versions.push(
                    *statement
                        .uses
                        .get(&symbol)
                        .expect("real body variable read"),
                );
            }
        }
        versions
    }

    /// `script` built by the public analysis module build (`build_cfg`'s
    /// faithful exception edges) as a module's top level; the in-crate
    /// original drove the private `CfgBuilder` with
    /// `with_faithful_exceptions` over the procedure body.
    fn analysis_function(
        registry: &CommandRegistry,
        script: &Script,
    ) -> tcl_binding::command_binding::cfg::Function {
        let mut module = tcl_lowering::lowering::lower_to_ir("", registry.facts());
        module.top_level = script.clone();
        let built =
            tcl_lowering::cfg_builder::build_cfg_with_registry(&module, false, registry.facts());
        tcl_core_types::Shared::into_inner(built.top_level)
    }

    /// `script` built without the analysis-only edges, through the public
    /// single-body entry.
    fn codegen_function(
        registry: &CommandRegistry,
        script: &Script,
    ) -> tcl_binding::command_binding::cfg::Function {
        tcl_lowering::cfg_builder::build_cfg_function_with_config(
            "::p",
            script,
            true,
            registry.facts(),
            false,
            tcl_lexer::LexerConfig::default(),
        )
    }

    fn fixture(
        setup: &str,
        body: &str,
        cleanup: &str,
        selection: RegionSelection,
    ) -> (
        CommandRegistry,
        crate::unit_support::native_entry::RetainedNativeFixture<Script>,
    ) {
        fixture_with_continuation(setup, body, cleanup, selection, "")
    }

    fn trusted_lifecycle_body(
        source: &str,
        registry: &CommandRegistry,
        trust: bool,
    ) -> crate::unit_support::native_entry::RetainedNativeFixture<Script> {
        let profile = registry
            .profile()
            .expect("selected lifecycle fixture profile");
        let provider = tcl_binding::command_binding::stock_body_provider_loader(
            tcl_registry::body_execution::TCLTEST_STOCK_PROVIDER,
            Some("2.5.11"),
        )
        .expect("audited stock provider");
        let providers = if trust { vec![provider] } else { Vec::new() };
        let entry = crate::unit_support::native_entry::captured_native_entry(profile);
        let mut lowerer =
            tcl_lowering::lowering::Lowerer::new(registry.facts()).with_dialect(Some(profile));
        lowerer.set_source_analysis_options(tcl_binding::command_binding::SourceAnalysisOptions {
            trusted_package_loaders: &providers,
            native_entry: Some(entry.as_entry()),
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_model::environment_ingress::authoring_native_compilation(),
            ..tcl_binding::command_binding::SourceAnalysisOptions::default()
        });
        let mut module = tcl_lowering::lowering::lower_to_ir_with(lowerer, source);
        if let Some(procedure) = {
            let id = fixture_id(&module.procedures, "::p");
            module.procedures.remove(&id)
        } {
            return entry.retain(procedure.body);
        }
        let original = module
            .facts
            .procedure_implementation_bodies
            .iter()
            .find(|body| body.command == "::p")
            .expect("original procedure declaration retained");
        let label = module
            .original_declaration_body_units
            .iter()
            .find(|(_, allocation)| *allocation == &original.allocation)
            .map(|(label, _)| *label)
            .expect("original declaration body unit");
        let body = module
            .body_units
            .remove(&label)
            .expect("retained body")
            .body;
        entry.retain(body)
    }

    fn fixture_with_continuation(
        setup: &str,
        body: &str,
        cleanup: &str,
        selection: RegionSelection,
        continuation: &str,
    ) -> (
        CommandRegistry,
        crate::unit_support::native_entry::RetainedNativeFixture<Script>,
    ) {
        let registry = CommandRegistry::build_default().project_for_profile(
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let source = format!(
            "package require tcltest\nproc p {{}} {{tcltest::test name description -setup {{{setup}}} -body {{{body}}} -cleanup {{{cleanup}}}; {continuation}}}"
        );
        let mut script = trusted_lifecycle_body(&source, &registry, true);
        let region = script.statements[0]
            .tokens_mut()
            .and_then(|tokens| tokens.facts.evaluated_body.as_deref_mut())
            .expect("stock provider must produce a shared source-point lifecycle");
        assert!(region.dependencies.iter().any(|dependency| matches!(
            dependency,
            tcl_binding::execution_region::ExecutionRegionDependency::ConditionalDispatch { .. }
        )));
        assert!(region.dependencies.iter().all(|dependency| !matches!(
            dependency,
            tcl_binding::execution_region::ExecutionRegionDependency::Dispatch(_)
                | tcl_binding::execution_region::ExecutionRegionDependency::PhaseDispatch { .. }
        )));
        region.selection = selection;
        region.repetition = tcl_binding::execution_region::RegionRepetition::Once;
        (registry, script)
    }

    #[test]
    fn setup_definitions_reach_body_through_normal_completion() {
        crate::install_surfaces();
        let (registry, script) = fixture("set x 1", "puts $x", "unset x", RegionSelection::MaySkip);
        let cfg = analysis_function(&registry, &script);
        assert_eq!(cfg.analysis_edges.len(), 1);
        let ssa = build_ssa(&cfg, registry.facts());
        let reads = read_versions(&ssa, "x");
        assert!(
            !reads.is_empty(),
            "phase body read is missing from SSA (blocks={})",
            ssa.blocks.len()
        );
        assert!(reads.iter().all(|version| *version != 0));
    }

    #[test]
    fn backend_cfg_keeps_original_invocation_and_omits_analysis_phases() {
        crate::install_surfaces();
        let (registry, script) = fixture("set x 1", "puts $x", "unset x", RegionSelection::MaySkip);
        let cfg = codegen_function(&registry, &script);
        assert_eq!(
            cfg.analysis_edges,
            [] as [(
                tcl_binding::command_binding::cfg::BlockId,
                tcl_binding::command_binding::cfg::BlockId
            ); 0]
        );
        assert_eq!(
            cfg.exception_edges,
            [] as [(
                tcl_binding::command_binding::cfg::BlockId,
                tcl_binding::command_binding::cfg::BlockId
            ); 0]
        );
        let statements: Vec<_> = cfg
            .blocks
            .values()
            .flat_map(|block| &block.statements)
            .collect();
        assert_eq!(statements, vec![&script.statements[0]]);
    }

    #[test]
    fn skipped_region_never_manufactures_script_definitions() {
        crate::install_surfaces();
        let (registry, script) = fixture("set x 1", "set y 2", "set z 3", RegionSelection::Never);
        let cfg = analysis_function(&registry, &script);
        let ssa = build_ssa(&cfg, registry.facts());
        for name in ["x", "y", "z"] {
            assert!(ssa.var_symbol(name).is_none());
        }
    }

    #[test]
    fn captured_lifecycle_requires_trusted_original_provider() {
        crate::install_surfaces();
        let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
        let registry = CommandRegistry::build_default().project_for_profile(profile);
        for (source, trust) in [
            (
                "package require tcltest; proc p {} {tcltest::test name description -body {return 1}}",
                false,
            ),
            (
                "package require tcltest; proc ::tcltest::set args {}; proc p {} {tcltest::test name description -body {return 1}}",
                true,
            ),
        ] {
            let script = trusted_lifecycle_body(source, &registry, trust);
            assert!(
                script
                    .statements
                    .iter()
                    .filter_map(Statement::tokens)
                    .all(|tokens| tokens.evaluated_body().is_none()),
                "missing or replaced provider dependency: {source}"
            );
        }
    }

    #[test]
    fn captured_return_routes_to_cleanup_without_leaving_procedure() {
        crate::install_surfaces();
        let (registry, script) = fixture_with_continuation(
            "set x 1",
            "return $x",
            "set cleaned 1",
            RegionSelection::Always,
            "puts $cleaned",
        );
        let cfg = analysis_function(&registry, &script);
        assert!(
            cfg.blocks
                .values()
                .all(|block| !matches!(block.terminator, Some(Terminator::Return { .. })))
        );
        let ssa = build_ssa(&cfg, registry.facts());
        assert!(
            ssa.blocks
                .values()
                .flat_map(|block| &block.statements)
                .any(
                    |statement| statement.statement.tokens().is_some_and(|tokens| tokens
                        .argv_texts
                        .first()
                        .is_some_and(|head| head == "return"))
                        && !statement.uses.is_empty()
                )
        );
        assert!(ssa.var_symbol("cleaned").is_some());
    }

    #[test]
    fn conditional_completion_does_not_borrow_changed_or_unknown_exit_lookup() {
        crate::install_surfaces();
        let registry = CommandRegistry::build_default()
            .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
        for prefix in [
            "proc exit args {return CUSTOM}; ",
            "rename [mystery] exit; ",
        ] {
            let source = format!(
                "package require tcltest; {prefix}proc p {{}} {{tcltest::test name description -body {{exit 0}}}}"
            );
            let script = trusted_lifecycle_body(&source, &registry, true);
            let cfg = analysis_function(&registry, &script);
            assert!(
                cfg.blocks.values().all(|block| !matches!(
                    block.terminator,
                    Some(Terminator::Complete {
                        route:
                            tcl_registry::completion_route::InvocationCompletionRoute::ProcessExit,
                        ..
                    })
                )),
                "lookup={prefix}"
            );
        }
    }

    #[test]
    fn process_exit_remains_terminal_inside_a_captured_phase() {
        crate::install_surfaces();
        let (registry, script) = fixture("", "exit 0", "set cleaned 1", RegionSelection::Always);
        let cfg = analysis_function(&registry, &script);
        assert!(cfg.blocks.values().any(|block| matches!(
            block.terminator,
            Some(Terminator::Complete {
                route: tcl_registry::completion_route::InvocationCompletionRoute::ProcessExit,
                ..
            })
        )));
    }

    #[test]
    fn generic_catch_shares_captured_return_and_partial_write_routing() {
        crate::install_surfaces();
        let registry = CommandRegistry::build_default().project_for_profile(
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let script = caller_body(
            "catch {set x 1; if {$condition} {return $x}; unset x; error stop} result; puts $result; puts $x",
            &registry,
        );
        let cfg = analysis_function(&registry, &script);
        assert!(
            cfg.blocks
                .values()
                .all(|block| !matches!(block.terminator, Some(Terminator::Return { .. })))
        );
        assert_ne!(
            cfg.exception_edges,
            [] as [(
                tcl_binding::command_binding::cfg::BlockId,
                tcl_binding::command_binding::cfg::BlockId
            ); 0]
        );
        let ssa = build_ssa(&cfg, registry.facts());
        for name in ["x", "result"] {
            assert_ne!(
                read_versions(&ssa, name),
                [] as [u32; 0],
                "missing {name} read (blocks={})",
                ssa.blocks.len()
            );
        }
    }

    #[test]
    fn literal_exit_in_catch_has_no_captured_resume_edge() {
        crate::install_surfaces();
        let registry = CommandRegistry::build_default().project_for_profile(
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let script = caller_body("catch {exit 0}; puts after", &registry);
        let cfg = analysis_function(&registry, &script);
        let exiting: Vec<_> = cfg
            .blocks
            .iter()
            .filter(|(_, block)| {
                matches!(
                    block.terminator,
                    Some(Terminator::Complete {
                        route:
                            tcl_registry::completion_route::InvocationCompletionRoute::ProcessExit,
                        ..
                    })
                )
            })
            .map(|(id, _)| id)
            .collect();
        assert_ne!(
            exiting,
            [] as [&tcl_binding::command_binding::cfg::BlockId; 0]
        );
        assert!(
            cfg.exception_edges
                .iter()
                .all(|(from, _)| !exiting.contains(&from))
        );
    }

    #[test]
    fn nested_process_exit_does_not_gain_a_cleanup_resume_edge() {
        crate::install_surfaces();
        let (registry, script) = fixture(
            "",
            "if {$condition} {exit 0}; return done",
            "set cleaned 1",
            RegionSelection::Always,
        );
        let cfg = analysis_function(&registry, &script);
        let exiting: Vec<_> = cfg
            .blocks
            .iter()
            .filter_map(|(id, block)| {
                block
                    .statements
                    .last()
                    .is_some_and(|statement| {
                        statement.tokens().is_some_and(|tokens| {
                            tokens.argv_texts.first().is_some_and(|head| head == "exit")
                        })
                    })
                    .then_some(*id)
            })
            .collect();
        assert_eq!(exiting.len(), 1);
        for id in exiting {
            assert!(matches!(
                cfg.blocks[&id].terminator,
                Some(Terminator::Complete {
                    route: tcl_registry::completion_route::InvocationCompletionRoute::ProcessExit,
                    ..
                })
            ));
            assert!(cfg.exception_edges.iter().all(|(from, _)| *from != id));
        }
    }

    #[test]
    fn nested_conditional_completion_requires_unchanged_original_exit_lookup() {
        crate::install_surfaces();
        let registry = CommandRegistry::build_default()
            .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
        for (prefix, body) in [
            (
                "proc exit args {return CUSTOM}; ",
                "if {$condition} {exit 0}",
            ),
            ("rename [mystery] exit; ", "if {$condition} {exit 0}"),
            ("", "if {[rename exit saved; expr 1]} {exit 0}"),
            (
                "proc replaceExit args {rename ::exit ::saved; proc ::exit args {return CUSTOM}}; ",
                "set condition 1; trace add variable condition read replaceExit; if {$condition} {exit 0}",
            ),
        ] {
            let source = format!(
                "package require tcltest; {prefix}proc p {{}} {{tcltest::test name description -body {{{body}}} -cleanup {{set cleaned 1}}}}"
            );
            let script = trusted_lifecycle_body(&source, &registry, true);
            let cfg = analysis_function(&registry, &script);
            assert!(
                cfg.blocks.values().all(|block| !matches!(
                    block.terminator,
                    Some(Terminator::Complete {
                        route:
                            tcl_registry::completion_route::InvocationCompletionRoute::ProcessExit,
                        ..
                    })
                )),
                "prefix={prefix}, body={body}"
            );
        }
    }

    #[test]
    fn repeated_lifecycle_adds_a_normal_backedge_without_re_evaluating_argv() {
        crate::install_surfaces();
        let (registry, mut script) =
            fixture("set x 1", "puts $x", "unset x", RegionSelection::MaySkip);
        match &mut script.statements[0] {
            Statement::Call {
                tokens: Some(tokens),
                ..
            }
            | Statement::Barrier {
                tokens: Some(tokens),
                ..
            } => {
                tokens.facts.evaluated_body.as_mut().unwrap().repetition =
                    RegionRepetition::MayRepeat;
            }
            _ => unreachable!(),
        }
        let cfg = analysis_function(&registry, &script);
        assert_eq!(cfg.analysis_edges.len(), 2);
        let arguments = cfg.blocks.values().flat_map(|block| &block.statements).filter(|statement| matches!(statement, Statement::Call { tokens: Some(tokens), .. } | Statement::Barrier { tokens: Some(tokens), .. } if tokens.synthetic == Some(SyntheticMarker::EvaluatedArguments))).count();
        assert_eq!(arguments, 1);
        let ssa = build_ssa(&cfg, registry.facts());
        assert_ne!(read_versions(&ssa, "x"), [] as [u32; 0]);
    }
}

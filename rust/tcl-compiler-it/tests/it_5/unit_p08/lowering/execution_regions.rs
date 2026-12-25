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

//! Moved from `rust/tcl-unit/src/lowering/execution_regions.rs`'s `tests` module (item 264a, package P08).

#![allow(unused_imports)]
pub(crate) use super::Lowerer;
pub(crate) use super::*;
pub(crate) use tcl_binding::command_binding::ExecutedScriptWords;
pub(crate) use tcl_binding::command_binding::ir::CommandTokens;
pub(crate) use tcl_binding::command_binding::ir::Script;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
pub(crate) use tcl_binding::execution_region::{
    EvaluatedBodyRegion, ExecutionRegionDependency, RegionSelection,
};
pub(crate) use tcl_binding::registry_invocation::effective_command_words;
use tcl_binding::variable_bindings::FunctionSourceTokens;
pub(crate) use tcl_registry::InvocationArguments;
pub(crate) use tcl_registry::body_execution::{
    BodyExecutionSelection, BodyExecutionSpec, BodyOperand,
};
pub(crate) use tcl_source::segment::SegmentedCommand;
pub(crate) use tcl_source::words::SourceSite;
pub(crate) use tcl_syntax::word_rules::WordValueRules;

mod tests {

    use crate::body_identity::{fixture_id, fixture_id_if_present};

    use super::*;
    use tcl_binding::command_binding::SourceAnalysisOptions;
    use tcl_binding::command_binding::declared_surface_package_loader;
    use tcl_binding::command_binding::ir::Statement;
    use tcl_binding::command_binding::stock_body_provider_loader;
    use tcl_lowering::lowering::lower_to_ir_with;
    use tcl_registry::CommandRegistry;

    #[test]
    fn declared_package_aliases_select_descriptors_and_keep_written_keys() {
        crate::install_surfaces();
        let registry = CommandRegistry::build_default();
        let policy =
            tcl_syntax::naming::NamePolicyProtocol::authored_tcl(tcl_dialect::TclVersion::V8_6);
        let lower = declared_surface_package_loader(registry.facts(), "itcl", policy).unwrap();
        let upper = declared_surface_package_loader(registry.facts(), "Itcl", policy).unwrap();
        assert_eq!(lower.command_surface, upper.command_surface);
        assert_eq!(lower.package, "itcl");
        assert_eq!(upper.package, "Itcl");
        assert!(declared_surface_package_loader(registry.facts(), "ITCL", policy).is_none());
    }

    #[test]
    fn possible_f5_conditional_retains_original_expression_ownership() {
        crate::install_surfaces();
        let profile = tcl_dialect::DialectProfile::irules();
        let mut registry = CommandRegistry::build_default();
        registry.load_irules();
        let source = r#"if { [HTTP::uri] contains "&key=" } { log local0. x }"#;
        let unit = tcl_unit::compilation_unit::CompilationUnit::build_for_profile(
            source,
            registry.facts(),
            false,
            profile,
        );
        let function = unit.function("::top").unwrap();
        let branches: Vec<_> = function
            .cfg
            .blocks
            .iter()
            .filter_map(|(block, data)| match &data.terminator {
                Some(tcl_binding::command_binding::cfg::Terminator::Branch {
                    condition_base,
                    ..
                }) => Some((*block, *condition_base)),
                _ => None,
            })
            .collect();
        assert_eq!(branches.len(), 1, "conditional entries: {branches:?}");
        let (block, base) = branches[0];
        assert_eq!(base, Some(4));
        assert!(
            matches!(
                function.cfg.blocks[&block].terminator.as_ref(),
                Some(tcl_binding::command_binding::cfg::Terminator::Branch {
                    condition: tcl_expr::ast::ExprNode::Binary {
                        op: tcl_expr::ast::BinOp::Contains,
                        ..
                    },
                    ..
                })
            ),
            "the possible branch retains selected F5 operator grammar"
        );
        let tokens = function
            .cfg
            .source_tokens_at(block, usize::MAX)
            .expect("original conditional input carrier");
        let nested: Vec<_> = tokens
            .nested_bindings()
            .iter()
            .map(|(offset, binding)| {
                (
                    *offset,
                    binding.unknown,
                    binding.may_be_absent,
                    binding
                        .targets
                        .iter()
                        .map(|target| target.command.as_str())
                        .collect::<Vec<_>>(),
                )
            })
            .collect();
        assert!(
            nested.iter().any(|(offset, unknown, absent, targets)| {
                *offset == 6 && !unknown && !absent && targets.contains(&"::HTTP::uri")
            }),
            "retained expression calls: {nested:?}"
        );
    }

    fn lower(source: &str, trust: bool) -> tcl_binding::command_binding::ir::Module {
        lower_stock_version(source, trust, "2.5.11")
    }

    fn lower_stock_version(
        source: &str,
        trust: bool,
        version: &str,
    ) -> tcl_binding::command_binding::ir::Module {
        let profile = tcl_dialect::DialectProfile::find("tcl8.6").expect("C Tcl profile");
        let registry = CommandRegistry::build_default().project_for_profile(profile);
        let provider = stock_body_provider_loader(
            tcl_registry::body_execution::TCLTEST_STOCK_PROVIDER,
            Some(version),
        )
        .unwrap();
        let providers = if trust { vec![provider] } else { Vec::new() };
        let mut lowerer = Lowerer::new(registry.facts()).with_dialect(Some(profile));
        lowerer.set_source_analysis_options(SourceAnalysisOptions {
            trusted_package_loaders: &providers,
            unknown_entry: false,
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_model::environment_ingress::authoring_native_compilation(),
            ..SourceAnalysisOptions::default()
        });
        lower_to_ir_with(lowerer, source)
    }

    fn region(module: &tcl_binding::command_binding::ir::Module) -> Option<&EvaluatedBodyRegion> {
        fixture_id_if_present(&module.procedures, "::p")
            .and_then(|id| module.procedures.get(&id))?
            .body
            .statements
            .iter()
            .find_map(|statement| match statement {
                Statement::Call {
                    tokens: Some(tokens),
                    ..
                }
                | Statement::Barrier {
                    tokens: Some(tokens),
                    ..
                } => tokens.evaluated_body(),
                _ => None,
            })
    }

    #[test]
    fn possible_handler_bodies_share_analysis_regions_without_opcode_permission() {
        use tcl_registry::native_compilation::{
            NativeCompilationContext, NativeCompilationFrame, NativeCompilationMode,
        };
        crate::install_surfaces();
        let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
        let profile = registry.profile().expect("F5 context");
        let mut lowerer = Lowerer::new(registry.facts()).with_dialect(Some(profile));
        lowerer.set_source_analysis_options(SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: NativeCompilationContext {
                mode: NativeCompilationMode::BytecodeObject,
                frame: NativeCompilationFrame::ScriptCode,
                catch_depth: Some(0),
                loop_depth: 0,
            },
            ..SourceAnalysisOptions::default()
        });
        let module = lower_to_ir_with(lowerer, "if 1 {set flag 1}; list final");
        let first = module.top_level.statements.first().unwrap();
        let tokens = first.tokens().expect("original invocation");
        assert!(
            tokens
                .source_binding()
                .unwrap()
                .proved_execution_target()
                .is_none()
        );
        let region = tokens.evaluated_body().expect("possible entered body");
        assert!(region.possible_bodies.is_some());
        assert_eq!(region.selection, RegionSelection::MaySkip);
        assert!(
            region
                .phases
                .iter()
                .any(|phase| !phase.script.statements.is_empty())
        );
        let cfg =
            tcl_lowering::cfg_builder::build_cfg_with_registry(&module, false, registry.facts());
        assert_ne!(
            cfg.top_level.analysis_edges,
            [] as [(
                tcl_binding::command_binding::cfg::BlockId,
                tcl_binding::command_binding::cfg::BlockId
            ); 0]
        );
    }

    #[test]
    fn conditional_case_sources_do_not_claim_entered_bodies() {
        crate::install_surfaces();
        let source = "proc p {mode} {switch -- $mode {a {for {set j 0} {$j < 3} {incr j} {puts $j}} default {puts $missing}}}";
        let module = lower(source, false);
        let region = region(&module).expect("selected possible switch topology");
        assert_eq!(
            region.residual_effects,
            tcl_binding::execution_region::WrapperEffectProjection::OpaqueResidual
        );
        let selected = region.possible_bodies.as_ref().expect("possible bodies");
        assert_eq!(selected.conditional_sources.len(), 2);
        let first = selected.conditional_sources[0]
            .as_ref()
            .expect("unchanged first arm");
        assert_eq!(
            first.source().try_text().unwrap(),
            "for {set j 0} {$j < 3} {incr j} {puts $j}"
        );
        assert!(matches!(
            first.frame(),
            tcl_names::variable::VariableExecutionFrame::Procedure { .. }
        ));
        let base = first.source().base() as usize;
        assert_eq!(
            &source.as_bytes()[base..base + first.source().text.len()],
            first.source().text.bytes()
        );
        assert!(
            region
                .phases
                .iter()
                .all(|phase| phase.script.statements.is_empty()),
            "conditional source must not manufacture entered phase statements"
        );
    }

    #[test]
    fn conditional_case_sources_decline_replaced_handlers() {
        crate::install_surfaces();
        let module = lower(
            "proc switch args {}; proc p {mode} {switch -- $mode {a {set j 0}}}",
            false,
        );
        assert!(region(&module).is_none());
    }

    #[test]
    fn case_list_possible_regions_enter_bodies_as_list_elements() {
        use tcl_registry::native_compilation::{
            NativeCompilationContext, NativeCompilationFrame, NativeCompilationMode,
            PossibleBodyTopology,
        };
        crate::install_surfaces();
        let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
        let profile = registry.profile().unwrap();
        let mut lowerer = Lowerer::new(registry.facts()).with_dialect(Some(profile));
        lowerer.set_source_analysis_options(SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: NativeCompilationContext {
                mode: NativeCompilationMode::BytecodeObject,
                frame: NativeCompilationFrame::ScriptCode,
                catch_depth: Some(0),
                loop_depth: 0,
            },
            ..SourceAnalysisOptions::default()
        });
        let module = lower_to_ir_with(
            lowerer,
            "set mode loud; switch $mode {loud {set debug 1} default {set debug 0}}",
        );
        let region = module
            .top_level
            .statements
            .iter()
            .filter_map(Statement::tokens)
            .find_map(CommandTokens::evaluated_body)
            .expect("possible case bodies");
        let selected = region.possible_bodies.as_ref().unwrap();
        assert!(
            matches!(&selected.topology, PossibleBodyTopology::CaseAlternatives(bodies)
            if bodies.len()==2 && bodies[0].list_element==Some(1)
                && bodies[1].list_element==Some(3))
        );
        assert_eq!(region.phases.len(), 2);
        assert!(selected.conditional_sources.iter().all(Option::is_some));
        for phase in &region.phases {
            assert_eq!(phase.script.statements.len(), 1);
            assert!(
                matches!(&phase.script.statements[0], Statement::Call { command, .. }
                if command=="set")
            );
            assert!(
                phase
                    .script
                    .source_edit_span(phase.script.statements[0].span())
                    .is_some()
            );
        }
        let cfg =
            tcl_lowering::cfg_builder::build_cfg_with_registry(&module, false, registry.facts());
        assert_ne!(
            cfg.top_level.analysis_edges,
            [] as [(
                tcl_binding::command_binding::cfg::BlockId,
                tcl_binding::command_binding::cfg::BlockId
            ); 0]
        );
    }

    #[test]
    fn qualified_and_imported_wrappers_share_the_same_lifecycle() {
        crate::install_surfaces();
        for head in ["tcltest::test", "test"] {
            let module = lower(
                &format!(
                    "package require tcltest\nnamespace import ::tcltest::test\nproc p {{}} {{ {head} n d -body {{puts $x}} -cleanup {{unset x}} -setup {{set x 1}} }}"
                ),
                true,
            );
            let region = region(&module).expect("proved stock wrapper must expose phases");
            assert_eq!(region.phases.len(), 3);
            assert!(
                matches!(region.phases[0].script.statements.first(), Some(Statement::AssignConst { name, .. }) if name == "x")
            );
            assert_eq!(
                region.phases[0].normal,
                tcl_binding::execution_region::RegionTarget::Phase(1)
            );
            assert_eq!(
                region.phases[0].abrupt,
                tcl_binding::execution_region::RegionTarget::Phase(2)
            );
        }
    }

    #[test]
    fn package_advertisement_and_replaced_wrapper_do_not_license_expansion() {
        crate::install_surfaces();
        let source = "package require tcltest\nproc p {} {tcltest::test n d -setup {set x 1} -body {puts $x}}";
        assert!(region(&lower(source, false)).is_none());
        let replaced = "package require tcltest\nproc ::tcltest::test {args} {}\nproc p {} {tcltest::test n d -body {puts $missing}}";
        assert!(region(&lower(replaced, true)).is_none());
    }

    #[test]
    fn helper_replacement_and_phase_hook_installation_decline_the_plan() {
        crate::install_surfaces();
        for source in [
            "package require tcltest\nproc ::tcltest::Skipped {args} {return 0}\nproc p {} {tcltest::test n d -body {puts $missing}}",
            "package require tcltest\nproc p {} {tcltest::test n d -setup {proc ::tcltest::EvalTest {args} {}} -body {puts $missing}}",
            "package require tcltest\nproc p {} {tcltest::test n d -setup {rename ::catch ::oldCatch} -body {return ok}}",
            "package require tcltest\nproc p {} {tcltest::test n d -body {rename ::tcltest::RunTest ::oldRunTest} -cleanup {puts done}}",
            "package require tcltest\ntrace add variable ::tcltest::testLevel write {apply {{args} {proc ::tcltest::EvalTest {args} {}}}}\nproc p {} {tcltest::test n d -body {puts $missing}}",
        ] {
            assert!(region(&lower(source, true)).is_none());
        }
    }

    #[test]
    fn issue_2286_default_c_authoring_entry_uses_real_setup_definitions() {
        crate::install_surfaces();
        let registry = CommandRegistry::build_default();
        for head in ["tcltest::test", "test"] {
            let source = format!(
                "package require tcltest\nnamespace import ::tcltest::test\nproc p {{}} {{{head} n d -setup {{set x 1}} -body {{puts $x; puts $missing}} -cleanup {{unset x}}}}"
            );
            let unit = tcl_unit::compilation_unit::CompilationUnit::build_for_dialect(
                &source,
                registry.facts(),
                false,
                "tcl8.6",
            );
            assert!(region(&unit.ir_module).is_some());
            let ssa = &unit
                .procedures
                .get(&fixture_id(&unit.procedures, "::p"))
                .expect("authored fixture body")
                .ssa;
            let read_versions = |name: &str| {
                let mut versions = Vec::new();
                for (block, body) in &ssa.blocks {
                    for (index, statement) in body.statements.iter().enumerate() {
                        if let Statement::Call { tokens, .. } | Statement::Barrier { tokens, .. } =
                            &statement.statement
                            && tokens.as_ref().is_some_and(|tokens| {
                                tokens.argv_texts.first().is_some_and(|head| head == "puts")
                            })
                            && let Some(symbol) = ssa.var_symbol_at(*block, index, name)
                        {
                            versions.push(
                                *statement
                                    .uses
                                    .get(&symbol)
                                    .expect("real variable substitution remains visible"),
                            );
                        }
                    }
                }
                versions
            };
            let x_reads = read_versions("x");
            assert!(
                !x_reads.is_empty(),
                "real body read is missing from SSA: {} blocks",
                ssa.blocks.len()
            );
            assert!(
                x_reads.iter().all(|version| *version != 0),
                "setup's normal completion must reach the body read"
            );
            assert!(read_versions("missing").contains(&0));
        }
    }

    #[test]
    fn scoped_provider_lifecycle_retains_conditional_dependencies() {
        crate::install_surfaces();
        let source = "package require tcltest\nproc p {} {tcltest::test n d -setup {set x 1} -body {puts $x} -cleanup {unset x}}";
        let module = lower(source, true);
        let region = region(&module).expect("scoped original lifecycle");
        assert!(region.dependencies.iter().any(|dependency| matches!(
            dependency, ExecutionRegionDependency::ConditionalDispatch { binding, .. }
                if binding.runtime_reachability() == tcl_binding::command_binding::SourceRuntimeReachability::Conditional
                    && binding.proved_execution_target().is_none()
        )));
        assert_eq!(region.dependencies.iter().filter(|dependency| matches!(
            dependency, ExecutionRegionDependency::ConditionalPhaseDispatch { binding, .. }
                if binding.runtime_reachability() == tcl_binding::command_binding::SourceRuntimeReachability::Conditional
                    && binding.proved_execution_target().is_none()
        )).count(), 3);
        assert!(region.dependencies.iter().all(|dependency| !matches!(
            dependency,
            ExecutionRegionDependency::Dispatch(_)
                | ExecutionRegionDependency::PhaseDispatch { .. }
        )));
    }

    #[test]
    fn core_and_provider_namespace_shadows_withdraw_stock_proof() {
        crate::install_surfaces();
        for source in [
            "package require tcltest\nproc ::tcltest::set {args} {return}\nproc p {} {tcltest::test n d -body {puts $missing}}",
            "proc ::puts {args} {}\npackage require tcltest\nproc p {} {tcltest::test n d -body {puts $missing}}",
            "package require tcltest\nproc ::puts {args} {}\nproc p {} {tcltest::test n d -body {puts $missing}}",
        ] {
            assert!(region(&lower(source, true)).is_none());
        }
    }

    #[test]
    fn unknown_version_optional_helpers_are_not_assumed_absent() {
        crate::install_surfaces();
        let provider =
            stock_body_provider_loader(tcl_registry::body_execution::TCLTEST_STOCK_PROVIDER, None)
                .unwrap();
        assert!(
            provider
                .optional_command_surface
                .iter()
                .any(|command| command == "::tcltest::TestOnce")
        );
        assert!(
            provider
                .lookup_dependencies
                .iter()
                .any(|dependency| dependency.head == "set" && dependency.namespace == "::tcltest")
        );
        let profile = tcl_dialect::DialectProfile::find("tcl8.6").expect("C Tcl profile");
        let registry = CommandRegistry::build_default().project_for_profile(profile);
        let providers = [provider];
        let mut lowerer = Lowerer::new(registry.facts()).with_dialect(Some(profile));
        lowerer.set_source_analysis_options(SourceAnalysisOptions {
            trusted_package_loaders: &providers,
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            ..SourceAnalysisOptions::default()
        });
        let module = lower_to_ir_with(
            lowerer,
            "package require tcltest\nproc ::tcltest::TestOnce {args} {}\nproc p {} {tcltest::test n d -body {puts $missing}}",
        );
        assert!(region(&module).is_none());
    }

    #[test]
    fn direct_framework_callback_state_replacement_withdraws_phase_proof() {
        crate::install_surfaces();
        for mutation in [
            "set ::tcltest::CustomMatch(exact) {apply {{args} {proc ::tcltest::CleanupTest {script} {}}}}",
            "tcltest::customMatch exact {apply {{args} {proc ::tcltest::CleanupTest {script} {}}}}",
        ] {
            let source = format!(
                "package require tcltest\n{mutation}\nproc p {{}} {{tcltest::test n d -setup {{set x 1}} -body {{puts $x}} -cleanup {{puts $missing}}}}"
            );
            assert!(region(&lower(&source, true)).is_none());
        }
    }

    #[test]
    fn repetition_value_contract_does_not_license_new_private_observers() {
        crate::install_surfaces();
        let source = "package require tcltest\ntrace add variable ::tcltest::Option(-iterations) read {apply {{args} {proc ::tcltest::EvalTest {args} {}}}}\nproc p {} {tcltest::test n d -setup {set x 1} -body {puts $x}}";
        assert!(region(&lower_stock_version(source, true, "2.6.0")).is_none());
    }
}

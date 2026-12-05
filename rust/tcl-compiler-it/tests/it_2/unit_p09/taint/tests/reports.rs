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

//! Function and unit reports: retained source owners, sink candidates, replay availability and deterministic order.

use super::*;
use tcl_binding::command_binding::ir_facts::ModuleBinding;

#[test]
fn original_module_sink_candidates_keep_conditional_source_and_refuse_foreign_owners() {
    crate::install_surfaces();
    let environment = tcl_registry::model::ingress::resolve_environment("tcl8.6");
    let context = environment.default_context_registry();
    let registry = context.commands();
    let profile = environment.unit_profile();
    let config = tcl_lexer::LexerConfig::for_profile(Some(profile));
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(&context),
        config,
    );
    let build = |source| {
        tcl_compiler::compilation_unit::CompilationUnit::build_with_analysis_input(
            source,
            tcl_compiler::compilation_unit::UnitBuildOptions {
                registry: registry.facts(),
                defer_top_level: false,
                config,
                dialect: Some(profile),
                external_call_sites: None,
                declared_commands: None,
            },
            None,
            &input,
        )
        .with_interprocedural(registry.facts(), Some(profile))
    };
    let source =
        "proc pass {x} {return $x}; proc danger {} {set u [gets stdin]; set p [pass $u]; exec $p}";
    let unit = build(source);
    let (body, procedure) = unit
        .ir_module
        .original_source_procedure_bodies()
        .find(|(_, procedure)| {
            procedure
                .body_source
                .as_deref()
                .is_some_and(|source| source.contains("exec $p"))
        })
        .unwrap();
    assert_eq!(
        procedure.body_kind,
        tcl_binding::command_binding::ir::ProcedureBodyKind::OriginalDeclaration
    );
    assert!(!unit.ir_module.procedures.contains_key(body));
    assert!(unit.ir_module.source_entry().native_entry.is_none());
    let warnings = |unit: &tcl_compiler::compilation_unit::CompilationUnit,
                    registry: &CommandRegistry| {
        let solved = tcl_compiler::taint_interproc::solve_interprocedural_taints(
            unit,
            registry.facts(),
            Some(profile),
        );
        let mut warnings = Vec::new();
        let _ = tcl_diagnostics::compiler_checks::push_taint_and_module_checks(
            unit,
            registry.facts(),
            Some(profile),
            &solved,
            None,
            &mut warnings,
        );
        warnings
    };
    assert!(
        warnings(&unit, registry)
            .iter()
            .any(|warning| warning.code == DiagCode::T100)
    );
    let mut missing = unit.clone();
    missing.ir_module.facts.retained_source_bindings = None;
    assert!(
        !warnings(&missing, registry)
            .iter()
            .any(|warning| warning.code == DiagCode::T100)
    );
    let mut changed = unit.clone();
    changed.ir_module.source = tcl_lexer::SourceImage::document("proc danger {} {return SAFE}");
    assert!(
        !warnings(&changed, registry)
            .iter()
            .any(|warning| warning.code == DiagCode::T100)
    );
    let foreign = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    assert!(
        !warnings(&unit, foreign)
            .iter()
            .any(|warning| warning.code == DiagCode::T100)
    );
    let shadowed =
        build("proc exec args {return SAFE}; proc danger {} {set u [gets stdin]; exec $u}");
    assert!(
        !warnings(&shadowed, registry)
            .iter()
            .any(|warning| warning.code == DiagCode::T100)
    );
}

#[test]
fn whole_unit_warning_query_requires_its_retained_positioned_source_owner() {
    crate::install_surfaces();
    // naming.source.retained-positioned-command-realm
    // docs/design/analysis/name-resolution-proofs/retained-positioned-command-realm.md
    // Explicit source ingress supplies the tainted value; no external evaluation is performed.
    let current =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let registry = current.commands();
    let (_owner, unit) = retained_warning_unit(
        "set payload [gets stdin]\nregexp -- $payload haystack",
        &current,
    );
    let positive = find_taint_warnings_for_cu(&unit, registry.facts(), None);
    assert!(
        positive
            .iter()
            .any(|warning| { warning.code == DiagCode::T103 && warning.variable == "payload" }),
        "the actual original source keeps its warning: {positive:?}"
    );
    let mut missing = unit.clone();
    missing.ir_module.facts.retained_source_bindings = None;
    let mut changed = unit.clone();
    changed.ir_module.source = tcl_lexer::SourceImage::document("regexp -- fixed haystack");
    let mut missing_snapshot = unit.clone();
    missing_snapshot.ir_module.registry_snapshot = None;
    for refused in vec![missing, changed, missing_snapshot].into_boxed_slice() {
        assert_eq!(
            find_taint_warnings_for_cu(&refused, registry.facts(), None),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }
    assert_eq!(
        find_taint_warnings_for_cu(&unit, registry.facts(), None),
        positive
    );
}

#[test]
fn actual_warning_wrapper_uses_the_retained_context_and_lexer() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // The sink's nested wrapper uses the same source-lattice owner as an
    // assigned value. No source-channel execution or mitigation is observed.
    let current =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let registry = current.commands();
    let (_owner, wrapped) = retained_warning_unit(
        "set payload [gets stdin]; puts [string length $payload]",
        &current,
    );
    let warnings = find_taint_warnings_for_cu(&wrapped, registry.facts(), None);
    assert!(
        warnings.iter().all(|warning| warning.variable != "payload"),
        "the sanitising wrapper consumes the payload: {warnings:?}"
    );
    let (_owner, bare) = retained_warning_unit("set payload [gets stdin]; puts $payload", &current);
    let warnings = find_taint_warnings_for_cu(&bare, registry.facts(), None);
    assert!(
        warnings.iter().any(|warning| warning.variable == "payload"),
        "{warnings:?}"
    );
}

#[test]
fn public_module_warning_projection_requires_matching_source_owners() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // These conditional source warnings retain metadata; no channel read
    // or output handler is executed by the source analysis.
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let registry = context.commands();
    let (_owner, native) =
        crate::unit_support::native_entry::captured_native_entry_with_owner(profile);
    let entry = tcl_binding::command_binding::SourceAnalysisEntry {
        native_entry: Some(std::sync::Arc::new(native)),
        invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
        native_compilation: tcl_model::environment_ingress::authoring_native_compilation(),
        ..Default::default()
    };
    let mut unit = tcl_compiler::compilation_unit::CompilationUnit::build_with_context_registry(
        "set payload [gets stdin]; puts $payload",
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: registry.facts(),
            defer_top_level: false,
            config: tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        Some(&entry),
        std::sync::Arc::clone(&context),
    );
    let input = unit.ir_module.source_metadata_input.clone().unwrap();
    let has_sink = |unit: &tcl_compiler::compilation_unit::CompilationUnit| {
        let traces = tcl_analysis::trace_facts::ModuleTraceFacts {
            traced_variables: &unit.ir_module.traced_variables,
            has_dynamic_variable_trace: unit.ir_module.has_dynamic_variable_trace,
            deferred_writes: &tcl_binding::command_binding::ir::NO_DEFERRED_WRITES,
        };
        find_taint_warnings_for_module_function(
            &unit.top_level,
            &unit.top_level.taints,
            &unit.top_level.sccp.executable_blocks,
            registry.facts(),
            &unit.ir_module,
            &HashSet::<String>::new(),
            traces,
        )
        .iter()
        .any(|warning| warning.code == DiagCode::T101)
    };
    assert!(has_sink(&unit));
    unit.ir_module.source_metadata_input = None;
    assert!(!has_sink(&unit), "missing module owner");
    unit.ir_module.source_metadata_input = Some(input.clone());
    unit.ir_module.lexer_config.strict_quoting = !input.lexer_config().strict_quoting;
    assert!(!has_sink(&unit), "stale module lexer");
    unit.ir_module.lexer_config = input.lexer_config();
    unit.ir_module.dialect_profile = Some(tcl_dialect::DialectProfile::find("tcl9.1").unwrap());
    assert!(!has_sink(&unit), "stale module profile");
    unit.ir_module.dialect_profile = Some(profile);
    assert!(has_sink(&unit));
}

#[test]
fn taint_warnings_emitted_in_deterministic_proc_order() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    use tcl_registry::model::ingress::resolve_environment;
    crate::install_surfaces();

    // Later declaration aaa sorts first. Each eval has one warning. On the
    // older C releases and Jim, exec also has two independent policies at $p.
    let source = "proc bbb {} { set p [gets stdin]; set v [exec $p]\n eval $v }\n\
                  proc aaa {} { set p [gets stdin]; set v [exec $p]\n eval $v }\n";
    for release in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let environment = resolve_environment(release);
        let context = environment.default_context_registry();
        let registry = context.commands();
        let profile = Some(environment.analyser_profile());
        let unit = CompilationUnit::build_for_dialect(source, registry.facts(), false, release)
            .with_interprocedural(registry.facts(), profile);
        let warnings = find_taint_warnings_for_cu(&unit, registry.facts(), profile);
        let tuple =
            |warning: &TaintWarning| (warning.code, warning.span.start(), warning.span.end());
        let eval: Vec<_> = warnings
            .iter()
            .filter(|warning| warning.sink_command == "eval")
            .map(|warning| (warning.variable.as_str(), tuple(warning)))
            .collect();
        assert_eq!(
            eval,
            [
                ("v", (DiagCode::T100, 117, 119)),
                ("v", (DiagCode::T100, 56, 58))
            ],
            "{release}"
        );
        if matches!(release, "tcl8.4" | "tcl8.5" | "tcl8.6" | "jim") {
            let all: Vec<_> = warnings
                .iter()
                .map(|warning| {
                    (
                        warning.sink_command.as_str(),
                        warning.variable.as_str(),
                        tuple(warning),
                    )
                })
                .collect();
            assert_eq!(
                all,
                [
                    ("exec", "p", (DiagCode::T100, 107, 109)),
                    ("exec", "p", (DiagCode::T102, 107, 109)),
                    ("eval", "v", (DiagCode::T100, 117, 119)),
                    ("exec", "p", (DiagCode::T100, 46, 48)),
                    ("exec", "p", (DiagCode::T102, 46, 48)),
                    ("eval", "v", (DiagCode::T100, 56, 58)),
                ],
                "{release}"
            );
        }
    }
}

#[test]
fn hosted_taint_diagnostics_use_current_source_metadata_without_native_handler_claims() {
    crate::install_surfaces();
    // Implementation contract: naming.consumer.hosted-source-taint-descriptor
    // docs/design/analysis/name-resolution-proofs/hosted-source-taint-descriptor.md
    let context =
        tcl_registry::model::ingress::resolve_environment("f5-irules").default_context_registry();
    let registry = context.commands();
    let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
    let source = "when HTTP_REQUEST {set x [HTTP::query]; HTTP::respond 200 content $x}";
    let options = tcl_compiler::compilation_unit::UnitBuildOptions {
        registry: registry.facts(),
        defer_top_level: false,
        config,
        dialect: Some(tcl_dialect::DialectProfile::irules()),
        external_call_sites: None,
        declared_commands: None,
    };
    let cu = tcl_compiler::compilation_unit::CompilationUnit::build_with_context_registry(
        source,
        options,
        None,
        std::sync::Arc::clone(&context),
    )
    .with_interprocedural(
        registry.facts(),
        Some(tcl_dialect::DialectProfile::irules()),
    );
    let diagnostics = tcl_diagnostics::compiler_checks::run_all_checks(
        &cu,
        registry.facts(),
        Some(tcl_dialect::DialectProfile::irules()),
    );
    let diagnostic = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == DiagCode::Irule3001)
        .expect("genuine conditional hosted sink");
    assert_eq!(
        diagnostic.taint_subject().unwrap().sink_command(),
        "HTTP::respond"
    );
    assert_eq!(
        diagnostic
            .evidence
            .source_context
            .as_ref()
            .unwrap()
            .image()
            .bytes(),
        source.as_bytes()
    );
    for negative in [
        "when HTTP_REQUEST {HTTP::respond 200 content literal}",
        "when HTTP_REQUEST {HTTP::respond 200 content {$x}}",
        "when HTTP_REQUEST {HTTP::respond 200 content \"$x$tail\"}",
        "proc HTTP::respond {args} {}; when HTTP_REQUEST {HTTP::respond 200 content $x}",
    ] {
        let unit = tcl_compiler::compilation_unit::CompilationUnit::build_with_context_registry(
            negative,
            options,
            None,
            std::sync::Arc::clone(&context),
        );
        let warnings = find_taint_warnings_for_cu(
            &unit,
            registry.facts(),
            Some(tcl_dialect::DialectProfile::irules()),
        );
        assert!(
            warnings
                .iter()
                .all(|warning| warning.code != DiagCode::Irule3001),
            "{negative}: {warnings:?}"
        );
    }
    // An unavailable TMM transition does not prove that a later event's
    // command is deleted. Its conditional hosted descriptor remains advice.
    let uncertain = "rename HTTP::respond {}; when HTTP_REQUEST {HTTP::respond 200 content $x}";
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_with_context_registry(
        uncertain,
        options,
        None,
        std::sync::Arc::clone(&context),
    );
    let warnings = find_taint_warnings_for_cu(
        &unit,
        registry.facts(),
        Some(tcl_dialect::DialectProfile::irules()),
    );
    assert!(
        warnings
            .iter()
            .any(|warning| warning.code == DiagCode::Irule3001)
    );
}

#[test]
fn required_replay_empty_success_differs_from_withdrawn_source_owner() {
    crate::install_surfaces();
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let registry = context.commands();
    let (_owner, unit) = retained_warning_unit("set value 1", &context);
    let current = taint_warning_report_for_cu(&unit, registry.facts(), None);
    assert_eq!(
        current.warnings,
        [] as [tcl_compiler::taint::TaintWarning; 0]
    );
    assert!(current.replays.is_complete());
    let mut withdrawn = unit.clone();
    withdrawn.ir_module.facts.retained_source_bindings = None;
    let missing = taint_warning_report_for_cu(&withdrawn, registry.facts(), None);
    assert_eq!(
        missing.warnings,
        [] as [tcl_compiler::taint::TaintWarning; 0]
    );
    assert!(!missing.replays.is_complete());
    assert!(matches!(
        missing.replays,
        TaintReplayAnalysis::Unavailable { .. }
    ));
}

#[test]
fn unavailable_nested_replay_retains_original_site_and_independent_warnings() {
    crate::install_surfaces();
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let registry = context.commands();
    let source = "set payload [gets stdin]\nregexp $payload haystack\n[eval $payload]";
    let (_owner, unit) = retained_warning_unit(source, &context);
    let proven = taint_warning_report_for_cu(&unit, registry.facts(), None).warnings;
    assert!(proven.iter().any(|warning| warning.code == DiagCode::T103));
}

#[test]
fn public_report_keeps_constructor_refusal_beside_an_independent_warning() {
    crate::install_surfaces();
    let baseline =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let mut supplied = tcl_registry::CommandRegistry::build_default();
    supplied.insert(tcl_registry::CommandSpec {
        state_transitions: tcl_registry::knowledge::Knowledge::Partial(
            tcl_registry::StateTransitionDescriptor::EMPTY,
        ),
        ..baseline.commands().get("proc").unwrap().clone()
    });
    let context = std::sync::Arc::new(baseline.with_command_store(std::sync::Arc::new(supplied)));
    let registry = context.commands();
    let source = "set payload [gets stdin]\nregexp $payload haystack\nrename puts replacement\n[puts $payload]";
    let (_owner, unit) = retained_warning_unit(source, &context);
    let report = taint_warning_report_for_cu(&unit, registry.facts(), None);
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.code == DiagCode::T103)
    );
    assert!(!report.replays.is_complete());
    let refusal = report
        .replays
        .unavailable_replays()
        .iter()
        .find(|residual| residual.reason == UnavailableTaintReplayReason::ProcedureConstructor)
        .expect("actual required scaffold constructor is unavailable");
    assert!(
        refusal
            .source
            .as_ref()
            .unwrap()
            .matches_module(&unit.ir_module, registry.facts())
    );
    assert_eq!(
        unit.ir_module
            .source
            .bytes()
            .get(refusal.span.as_range())
            .unwrap(),
        b"[puts $payload]"
    );
}

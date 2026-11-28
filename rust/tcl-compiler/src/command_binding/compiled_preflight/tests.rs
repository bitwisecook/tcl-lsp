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

use super::*;
use crate::command_binding::SourceAnalysisOptions;
use tcl_registry::native_compilation::{NativeCompilationContext, NativeCompilationFrame};

fn analyse(
    source: &str,
) -> crate::environment_ingress::RetainedNativeFixture<SourceCommandBindings> {
    let profile = tcl_dialect::DialectProfile::find("tcl8.4").unwrap();
    let entry: crate::environment_ingress::CapturedNativeEntry =
        crate::environment_ingress::captured_native_entry(profile);
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::default(),
        &tcl_registry::CommandRegistry::build_default(),
        SourceAnalysisOptions {
            native_entry: Some(&entry),
            invocation_dialect: Some(tcl_native_model::InvocationDialect::for_version(
                tcl_dialect::TclVersion::V8_4,
            )),
            native_compilation: NativeCompilationContext {
                mode: NativeCompilationMode::BytecodeObject,
                frame: NativeCompilationFrame::ProcedureCode,
                loop_depth: 0,
                catch_depth: Some(0),
            },
            ..SourceAnalysisOptions::default()
        },
    );
    entry.retain(bindings)
}

#[test]
fn definite_compile_error_prevents_earlier_effects_and_dead_code_execution() {
    let source = "rename set saved; return; set x extra bad";
    let analysis = analyse(source);
    let failure = analysis.native_compilation_failure_at(0).unwrap();
    assert_eq!(
        failure.failure.message.as_deref(),
        Some("wrong # args: should be \"set varName ?newValue?\"")
    );
    assert!(!analysis.has_site(0));
    assert!(
        super::super::source_binding(&analysis.final_state, "set", "::")
            .proved_target()
            .is_some_and(|target| target.registry_backed)
    );
}

#[test]
fn parent_compiled_child_retains_admission_when_runtime_fallback_is_opaque() {
    for body in ["set selected YES", "set ::a(new) NEW"] {
        assert_original_child_compilation(body);
    }
}

fn assert_original_child_compilation(body: &str) {
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let registry = tcl_registry::CommandRegistry::build_default().project_for_profile(profile);
    let config = tcl_lexer::LexerConfig::from_grammar(profile.grammar);
    let entry: crate::environment_ingress::CapturedNativeEntry =
        crate::environment_ingress::captured_native_entry(profile);
    let source = format!("if {{$flag}} {{{body}}}");
    let compilation = tcl_registry::native_compilation::NativeCompilationContext {
        mode: NativeCompilationMode::BytecodeObject,
        frame: tcl_registry::native_compilation::NativeCompilationFrame::ScriptCode,
        ..Default::default()
    };
    let analysed = SourceCommandBindings::analyse_with_options(
        &source,
        config,
        &registry,
        SourceAnalysisOptions {
            native_entry: Some(&entry),
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: compilation,
            ..Default::default()
        },
    );
    let offset = u32::try_from(source.find(body).unwrap()).unwrap();
    let original = analysed
        .invocation_at_source("set", offset)
        .native_compilation_admission_selection();
    assert_ne!(
        original,
        tcl_registry::native_compilation::NativeCompilationSelection::Unknown
    );
    let namespace = tcl_names::namespace::SourceNamespaceKey::from_native_entry(&entry).unwrap();
    let frame = tcl_names::variable::VariableExecutionFrame::Global
        .with_namespace_identity(namespace.clone());
    let context = original_child_context(compilation, config, &registry, offset, &frame);

    assert_authored_child_context_is_unknown(&analysed, body, context);
    for same_source in [true, false] {
        let mut inventory = analysed.clone();
        let mut late = analysed.final_state.as_ref().clone();
        if !same_source {
            late.current_source_origin = Some(Arc::new(
                tcl_names::origin::SourceOriginId::authored(&Arc::from(format!("{source}\n"))),
            ));
            inventory
                .root_origin
                .clone_from(&late.current_source_origin);
        }
        late.mark_opaque_binding_mutation();
        inventory.walk_source(body, offset, &mut late, &context);
        let site = CommandAllocationSite {
            source: Arc::clone(inventory.root_origin.as_ref().unwrap()),
            offset,
        };
        assert!(inventory.compilation_provider_required.contains(&site));
        assert_eq!(
            inventory.native_compilation_provider_required_at(offset),
            !same_source
        );
        assert!(late.has_opaque_domain());
        let binding = inventory.invocation_at_source("set", offset);
        assert_eq!(
            binding.native_compilation_admission_selection(),
            if same_source {
                original
            } else {
                tcl_registry::native_compilation::NativeCompilationSelection::Unknown
            }
        );
        assert!(binding.proved_execution_target().is_none());
        if same_source {
            // An actual new compilation of the enclosing command with a
            // missing parent slot cannot borrow the old child's recipe.
            let mut reentry = analysed.final_state.as_ref().clone();
            reentry.remove(tcl_names::command::SourceCommandKey::slot(
                namespace.clone(),
                "if".into(),
            ));
            inventory.walk_source(
                &source,
                0,
                &mut reentry,
                &SourceExecutionContext {
                    invocation_offset: 0,
                    ..context
                },
            );
            assert_eq!(
                inventory
                    .invocation_at_source("set", offset)
                    .native_compilation_admission_selection(),
                tcl_registry::native_compilation::NativeCompilationSelection::Unknown
            );
        }
    }
}

fn assert_authored_child_context_is_unknown(
    analysed: &SourceCommandBindings,
    body: &str,
    context: SourceExecutionContext<'_>,
) {
    // An authored presentation of the same namespace cannot stand in for
    // the original native entry, even when the source image is unchanged.
    let mut inventory = analysed.clone();
    let mut state = analysed.final_state.as_ref().clone();
    state.mark_opaque_binding_mutation();
    inventory.walk_source(
        body,
        context.invocation_offset,
        &mut state,
        &SourceExecutionContext {
            frame: &tcl_names::variable::VariableExecutionFrame::Global,
            namespace_key: None,
            ..context
        },
    );
    let binding = inventory.invocation_at_source("set", context.invocation_offset);
    assert_eq!(
        binding.native_compilation_admission_selection(),
        tcl_registry::native_compilation::NativeCompilationSelection::Unknown
    );
    assert!(binding.proved_execution_target().is_none());
}

fn original_child_context<'a>(
    compilation: tcl_registry::native_compilation::NativeCompilationContext,
    config: tcl_lexer::LexerConfig,
    registry: &'a tcl_registry::CommandRegistry,
    offset: u32,
    frame: &'a tcl_names::variable::VariableExecutionFrame,
) -> SourceExecutionContext<'a> {
    SourceExecutionContext {
        original_logical_body: None,
        control: crate::command_binding::source_execution_control::SourceExecutionControl::new(
            compilation,
            tcl_lexer::SourceSegmentationPurpose::NestedScript,
            crate::command_binding::SourceBodyEntryPurpose::Selected,
            tcl_dialect::model::InvocationRealm::RuleLoader,
        ),
        compilation_snapshot: None,
        selected_compilation: None,
        original_variable_compilation: None,
        namespace: "::",
        config,
        registry,
        depth: 0,
        frame,
        invocation_offset: offset,
        variable_read_owner: None,
        original_written_projection: None,
        written_arguments: None,
        written_values: None,
        written_name_values: None,
        written_representations: None,
        written_objects: None,
        written_method_prefixes: None,
        written_variable_reads: None,
        namespace_key: frame.namespace_identity(),
        expression_source: None,
    }
}

#[test]
fn compilation_error_observers_mutate_before_catch_continuation() {
    for (subject, mode) in [
        ("::errorCode", "w"),
        ("::errorInfo", "w"),
        ("::unrelated", "w"),
        ("::errorCode", "r"),
        ("::errorInfo", "r"),
    ] {
        let source = format!(
            "proc observer {{args}} {{proc set {{args}} {{return CUSTOM}}}}\n\
                 trace variable {subject} {mode} observer\n\
                 proc p {{}} {{set ::before 1; set x extra bad}}\n\
                 catch {{p}}\nset x 1"
        );
        let analysis = SourceCommandBindings::analyse_with_options(
            &source,
            tcl_lexer::LexerConfig::default(),
            &tcl_registry::CommandRegistry::build_default(),
            SourceAnalysisOptions {
                invocation_dialect: Some(tcl_native_model::InvocationDialect::for_version(
                    tcl_dialect::TclVersion::V8_4,
                )),
                native_compilation: crate::environment_ingress::authoring_native_compilation(),
                ..SourceAnalysisOptions::default()
            },
        );
        let offset = u32::try_from(source.rfind("set x 1").unwrap()).unwrap();
        let binding = analysis.invocation_at_source("set", offset);
        let states = analysis
            .points
            .iter()
            .filter(|point| point.dispatch)
            .map(|point| {
                (
                    point.head.as_deref(),
                    point.offset,
                    point.state.opaque_domain,
                    point.state.source_variables.dynamic_traces,
                    point.state.source_variables.traced.len(),
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            binding.proved_execution_target().is_some(),
            subject == "::unrelated" || mode == "r",
            "{subject} {mode}: lookup unknown={}, compile unknown={}, states={states:?}",
            binding.unknown,
            binding.compiled_execution_unknown(),
        );
    }
}

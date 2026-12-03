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

use tcl_names::command::BindingKind;

use tcl_compiler::command_binding::SourceAnalysisOptions;
use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;
use tcl_registry::native_compilation::NativeCompilationContext;
use tcl_registry::native_compilation::NativeCompilationFrame;
use tcl_registry::native_compilation::NativeCompilationMode;
use tcl_runtime_api::native_compilation::NativeCommandImplementation;
use tcl_runtime_api::native_compilation::NativeCompilationBinding;
use tcl_runtime_api::native_compilation::NativeCompilationEntry;
use tcl_runtime_api::native_compilation::NativeCompilationNamespace;
use tcl_runtime_api::native_compilation::NativeInterpreterIdentity;

fn entry(implementation: NativeCommandImplementation) -> NativeCompilationEntry {
    NativeCompilationEntry {
        interpreter: NativeInterpreterIdentity {
            owner: 1,
            interpreter: 2,
        },
        epoch: 3,
        profile: tcl_dialect::DialectProfile::plain_tcl().cache_key(),
        invocation_policy: Some(tcl_dialect::DialectProfile::plain_tcl().cache_key()),
        expression_policy: None,
        execution_point: tcl_native_model::InvocationDialect::for_version(
            tcl_dialect::TclVersion::V9_0,
        )
        .execution_point(),
        execution_name_policy: None,
        name_protocol: Some(
            tcl_syntax::naming::NamePolicyProtocol::for_native_point(
                tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::TCL_9_0),
            )
            .unwrap(),
        ),
        compiled_variable_protocol: None,
        compiled_local_layout: None,
        oo_classes: None,
        ensemble_target_objects: None,
        source_string_protocol: None,
        lexer_grammar: None,
        inline_compilation_disabled: false,
        direct_evaluation: false,
        authored_tmm_static: None,
        namespace_variable_tables: None,
        empty_literal_world: None,
        compiler_pass_environment: None,
        command_resolvers: None,
        variable_observers:
            tcl_runtime_api::native_compilation::NativeVariableObserverPresence::Unknown,
        math_functions: None,
        closed: true,
        current_namespace: 0,
        frame: tcl_runtime_api::native_compilation::NativeCompilationFrame::Global,
        commands: vec![NativeCompilationBinding {
            slot: tcl_core_types::NativeByteCommandSlot::new(
                tcl_core_types::ByteNamespacePath::root(),
                "set".into(),
            ),
            namespace_token: 0,
            token: 4,
            implementation_generation: u64::MAX,
            compiler_hook: match &implementation {
                NativeCommandImplementation::Registry {
                    compiler_hook: true,
                    ..
                } => tcl_runtime_api::native_compilation::NativeCompilerHookPresence::Present,
                NativeCommandImplementation::Registry {
                    compiler_hook: false,
                    ..
                } => tcl_runtime_api::native_compilation::NativeCompilerHookPresence::Absent,
                _ => tcl_runtime_api::native_compilation::NativeCompilerHookPresence::Unknown,
            },
            implementation,
            compiler: None,
            procedure_header: None,
            has_execution_trace: false,
        }]
        .into(),
        namespaces: vec![NativeCompilationNamespace {
            path: tcl_core_types::ByteNamespacePath::root(),
            jim_namespace_object: None,
            token: 0,
            visible: true,
            exports: Vec::new(),
            command_path: Vec::new(),
            unknown_handler: None,
        }],
    }
}

fn select_fixture_native_point(
    snapshot: &mut NativeCompilationEntry,
    version: tcl_dialect::TclVersion,
) {
    let point = tcl_native_model::InvocationDialect::for_version(version)
        .execution_point()
        .expect("measured C fixture point");
    snapshot.execution_point = Some(point);
    snapshot.name_protocol = tcl_syntax::naming::NamePolicyProtocol::for_native_point(point);
    snapshot.source_string_protocol =
        Some(tcl_syntax::native_string::NativeStringProtocol::C(version));
    snapshot.lexer_grammar = Some(
        tcl_dialect::DialectProfile::find(version.dialect_profile_name())
            .unwrap()
            .grammar,
    );
    let mut identity = 1;
    snapshot.ensemble_target_objects = Some(snapshot.commands.iter().flat_map(|command| {
            command.compiler.as_ref().and_then(|compiler| compiler.ensemble.as_ref()).into_iter().flat_map(move |configuration| {
                configuration.map.iter().flat_map(move |(member, prefix)| prefix.iter().enumerate().map(move |(position, name)| (command.token, member.clone(), position, name.clone())))
            })
        }).map(|(token, member, position, name)| {
            let row = tcl_runtime_api::native_compilation::NativeEnsembleTargetObservation {
                ensemble_token: token, member, prefix_index: position, object_identity: identity,
                resident_name: name.clone(), primary: if name.is_some() { tcl_runtime_api::native_compilation::NativeEnsembleTargetPrimary::StockString } else { tcl_runtime_api::native_compilation::NativeEnsembleTargetPrimary::Unavailable },
            };
            identity += 1; row
        }).collect());
}

fn analyse(entry: &NativeCompilationEntry) -> SourceCommandBindings {
    analyse_source(entry, "set x 1")
}

fn analyse_source(entry: &NativeCompilationEntry, source: &str) -> SourceCommandBindings {
    SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::default(),
        tcl_registry::CommandRegistry::build_default().facts(),
        SourceAnalysisOptions {
            native_entry: Some(entry),
            invocation_dialect: Some(tcl_native_model::InvocationDialect::for_version(
                tcl_dialect::TclVersion::V9_0,
            )),
            native_compilation: NativeCompilationContext {
                mode: NativeCompilationMode::BytecodeObject,
                frame: NativeCompilationFrame::ScriptCode,
                loop_depth: 0,
                catch_depth: Some(0),
            },
            ..SourceAnalysisOptions::default()
        },
    )
}

fn imported_entry(mut snapshot: NativeCompilationEntry) -> NativeCompilationEntry {
    let mut imported = snapshot.commands[0].clone();
    if imported.compiler.is_none()
        && let NativeCommandImplementation::Registry {
            identity,
            compiler_hook: true,
        } = &imported.implementation
    {
        imported.compiler = Some(tcl_runtime_api::native_compilation::NativeCommandCompiler {
            registry_identity: identity.clone(),
            ensemble: None,
        });
    }
    snapshot.commands[0].slot.simple = "origin".into();
    imported.token = 100;
    imported.implementation_generation = 101;
    imported.implementation = NativeCommandImplementation::Imported {
        interpreter: snapshot.interpreter,
        token: snapshot.commands[0].token,
        slot: Some(snapshot.commands[0].slot.clone()),
    };
    snapshot.commands.push(imported);
    snapshot
}

#[test]
fn namespace_unknown_handler_does_not_taint_known_native_compiler_lookup() {
    use tcl_compiler::command_binding::SourceCommandSlotPresence as Presence;
    use tcl_registry::native_compilation::NativeCompilationSelection as Selection;
    crate::install_surfaces();
    let mut snapshot = entry(NativeCommandImplementation::Registry {
        identity: "set".to_owned(),
        compiler_hook: true,
    });
    snapshot.commands[0].compiler =
        Some(tcl_runtime_api::native_compilation::NativeCommandCompiler {
            registry_identity: "set".into(),
            ensemble: None,
        });
    select_fixture_native_point(&mut snapshot, tcl_dialect::TclVersion::V9_0);
    snapshot.namespaces[0].unknown_handler = Some(vec![None]);
    let mut default_handler = snapshot.commands[0].clone();
    default_handler.slot.simple = "unknown".into();
    default_handler.token = 5;
    default_handler.compiler_hook =
        tcl_runtime_api::native_compilation::NativeCompilerHookPresence::Absent;
    default_handler.implementation = NativeCommandImplementation::Registry {
        identity: "unknown".to_owned(),
        compiler_hook: false,
    };
    snapshot.commands.push(default_handler);
    let inventory = analyse(&snapshot);
    let known = inventory.invocation_at_source("set", 0);
    assert_eq!(known.selected_slot_presence(), Presence::present());
    assert!(matches!(
        known.native_compilation_admission_selection(),
        Selection::Inline { .. }
    ));
    assert!(!inventory.native_compilation_provider_required_at(0));
    for name in ["missing", "::missing"] {
        let missing = known.lookup_command_word(name);
        assert_eq!(missing.selected_slot_presence(), Presence::absent());
        assert_eq!(
            missing.selected_slot_diagnostic_presence(),
            Presence::unavailable()
        );
        assert!(missing.unknown);
        assert_eq!(
            missing.targets,
            [] as [tcl_compiler::command_binding::SourceCommandTarget; 0]
        );
    }
    snapshot.commands[0].compiler_hook =
        tcl_runtime_api::native_compilation::NativeCompilerHookPresence::Absent;
    let inventory = analyse(&snapshot);
    assert_eq!(
        inventory
            .invocation_at_source("set", 0)
            .native_compilation_admission_selection(),
        Selection::Generic
    );
    assert!(!inventory.native_compilation_provider_required_at(0));
    snapshot.namespaces[0].command_path = vec![999];
    let inventory = analyse(&snapshot);
    // The actual local row stops lookup before the unavailable later
    // path. Native path-stop controls preserve LOCAL/ROOT without running
    // the unknown handler; only a reached miss needs the later geometry.
    assert_eq!(
        inventory
            .invocation_at_source("set", 0)
            .native_compilation_admission_selection(),
        Selection::Generic
    );
    assert!(!inventory.native_compilation_provider_required_at(0));
    let missing = analyse_source(&snapshot, "missing value");
    assert_eq!(
        missing
            .invocation_at_source("missing", 0)
            .native_compilation_admission_selection(),
        Selection::Unknown
    );
    assert!(missing.native_compilation_provider_required_at(0));
}

#[test]
fn logical_invocation_policy_cannot_supply_a_missing_actual_compiler_point() {
    crate::install_surfaces();
    let mut snapshot = imported_entry(entry(NativeCommandImplementation::Registry {
        identity: "set".to_owned(),
        compiler_hook: true,
    }));
    snapshot.execution_point = None;
    let proof = analyse(&snapshot).invocation_at_source("set", 0);
    assert_eq!(
        proof.native_compilation_admission_selection(),
        tcl_registry::native_compilation::NativeCompilationSelection::Unknown
    );
    assert!(proof.admitted_inline_invocation().is_none());
    assert!(analyse(&snapshot).native_compilation_provider_required_at(0));
}

#[test]
fn imported_raw_hook_is_independent_of_current_callable_origin() {
    use tcl_registry::native_compilation::NativeCompilationSelection as Selection;
    use tcl_runtime_api::native_compilation::NativeCompilerHookPresence as Hook;
    crate::install_surfaces();
    for (raw, origin, expected) in [
        (Hook::Absent, Hook::Present, Some(Selection::Generic)),
        (Hook::Present, Hook::Absent, None),
        (Hook::Unknown, Hook::Present, Some(Selection::Unknown)),
    ] {
        let mut snapshot = imported_entry(entry(NativeCommandImplementation::Registry {
            identity: "set".to_owned(),
            compiler_hook: true,
        }));
        select_fixture_native_point(&mut snapshot, tcl_dialect::TclVersion::V9_0);
        snapshot.commands[0].compiler_hook = origin;
        snapshot.commands[1].compiler_hook = raw;
        let proof = analyse(&snapshot).invocation_at_source("set", 0);
        if let Some(expected) = expected {
            assert_eq!(
                proof.native_compilation_admission_selection(),
                expected,
                "{raw:?}/{origin:?}"
            );
        } else {
            assert!(
                matches!(
                    proof.native_compilation_admission_selection(),
                    Selection::Inline { .. }
                ),
                "{raw:?}/{origin:?}"
            );
        }
        assert!(
            proof
                .targets
                .iter()
                .any(|target| target.registry_backed && target.command == "set")
        );
        snapshot.commands[1].has_execution_trace = true;
        assert_eq!(
            analyse(&snapshot)
                .invocation_at_source("set", 0)
                .native_compilation_admission_selection(),
            Selection::Generic
        );
    }
}

#[test]
fn copied_imported_registration_requires_original_source_string_protocol() {
    use tcl_registry::native_compilation::NativeCompilationSelection as Selection;
    crate::install_surfaces();
    for implementation in [
        NativeCommandImplementation::Opaque,
        NativeCommandImplementation::Registry {
            identity: "list".to_owned(),
            compiler_hook: true,
        },
    ] {
        let mut snapshot = imported_entry(entry(NativeCommandImplementation::Registry {
            identity: "set".to_owned(),
            compiler_hook: true,
        }));
        select_fixture_native_point(&mut snapshot, tcl_dialect::TclVersion::V9_0);
        snapshot.commands[0].implementation = implementation;
        let admitted = analyse(&snapshot).invocation_at_source("set", 0);
        let proof = admitted
            .admitted_inline_invocation()
            .expect("original C9 source issuer");
        assert_eq!(proof.target.registry_identity(), Some("set"));
        assert_eq!(proof.compiler_prerequisite.as_ref().unwrap().token, 100);
        assert_eq!(
            proof
                .target
                .identity
                .as_ref()
                .unwrap()
                .runtime
                .unwrap()
                .token,
            100
        );

        // Hook, recipe, raw wrapper and changed callable remain identical;
        // absence of the physical source-string issuer withdraws CPP only.
        snapshot.source_string_protocol = None;
        let missing = analyse(&snapshot).invocation_at_source("set", 0);
        assert_eq!(
            missing.native_compilation_admission_selection(),
            Selection::Unknown
        );
        assert!(missing.admitted_inline_invocation().is_none());
        assert_eq!(snapshot.commands[1].token, 100);
        assert_eq!(
            snapshot.commands[1]
                .compiler
                .as_ref()
                .unwrap()
                .registry_identity,
            "set"
        );
    }
}

#[test]
fn imported_registration_does_not_follow_replaced_callable_semantics() {
    use tcl_registry::native_compilation::NativeCompilationSelection as Selection;
    crate::install_surfaces();
    for implementation in [
        NativeCommandImplementation::Opaque,
        NativeCommandImplementation::Registry {
            identity: "list".to_owned(),
            compiler_hook: true,
        },
    ] {
        let mut snapshot = imported_entry(entry(NativeCommandImplementation::Registry {
            identity: "set".to_owned(),
            compiler_hook: true,
        }));
        select_fixture_native_point(&mut snapshot, tcl_dialect::TclVersion::V9_0);
        snapshot.commands[0].implementation = implementation;
        let analysis = analyse(&snapshot);
        let proof = analysis.invocation_at_source("set", 0);
        let Selection::Inline { operation, .. } = proof.native_compilation_admission_selection()
        else {
            panic!("copied Set compiler remains available independently of callable origin");
        };
        let admitted = proof.admitted_inline_invocation().unwrap();
        assert_eq!(admitted.target.command, "set");
        assert_eq!(admitted.operation, operation);
        assert_eq!(admitted.compiler_prerequisite.as_ref().unwrap().token, 100);
        assert!(proof.targets.iter().all(|target| target.command != "set"));
        assert!(
            proof
                .proved_target()
                .is_none_or(|target| target.command != "set")
        );
    }
}

#[test]
fn imported_noop_prerequisite_names_the_actual_raw_wrapper() {
    use tcl_runtime_api::native_compilation::NativeCompilerHookPresence as Hook;
    crate::install_surfaces();
    let mut original = entry(NativeCommandImplementation::Opaque);
    original.commands[0].compiler_hook = Hook::Present;
    original.commands[0].procedure_header =
        Some(tcl_dialect::NativeProcedureHeaderCompilation::NoOp);
    let mut snapshot = imported_entry(original);
    snapshot.commands[0].compiler_hook = Hook::Absent;
    snapshot.commands[0].procedure_header =
        Some(tcl_dialect::NativeProcedureHeaderCompilation::Absent);
    let analysis = analyse(&snapshot);
    let proof = analysis.invocation_at_source("set", 0);
    let [selected] = proof.compiled_candidates.as_slice() else {
        panic!("raw imported NoOp must emit its actual operation")
    };
    let prerequisite = selected.procedure_header_prerequisite.as_ref().unwrap();
    assert_eq!(prerequisite.token, 100);
    assert_eq!(prerequisite.implementation_generation, 101);
}

#[test]
fn imported_ensemble_retains_copied_hook_and_actual_raw_prerequisite() {
    use tcl_registry::native_compilation::NativeCompilationSelection as Selection;
    use tcl_runtime_api::native_compilation::NativeCompilerHookPresence as Hook;
    crate::install_surfaces();
    for version in [
        tcl_dialect::TclVersion::V8_5,
        tcl_dialect::TclVersion::V8_6,
        tcl_dialect::TclVersion::V9_0,
        tcl_dialect::TclVersion::V9_1,
    ] {
        let mut snapshot = imported_entry(mapped_ensemble_entry(Some("::helper")));
        let raw = snapshot.commands.len() - 1;
        snapshot.commands[0].compiler_hook = Hook::Absent;
        let analysis = analyse_mapped_ensemble(&snapshot, version);
        let proof = analysis.invocation_at_source("info", 0);
        if version == tcl_dialect::TclVersion::V8_5 {
            assert_eq!(
                proof.native_compilation_admission_selection(),
                Selection::Generic
            );
        } else {
            let prerequisite = proof
                .named_invocation()
                .expect("actual copied ensemble hook")
                .compiler_prerequisite
                .as_ref()
                .unwrap();
            assert_eq!(prerequisite.token, snapshot.commands[raw].token);
            assert_eq!(prerequisite.implementation_generation, 101);
        }
        snapshot.commands[raw].compiler_hook = Hook::Absent;
        snapshot.commands[0].compiler_hook = Hook::Present;
        assert_eq!(
            analyse_mapped_ensemble(&snapshot, version)
                .invocation_at_source("info", 0)
                .native_compilation_admission_selection(),
            Selection::Generic
        );
    }
}

#[test]
fn actual_observer_table_closes_only_callback_uncertainty() {
    use tcl_runtime_api::native_compilation::NativeVariableObserverPresence as Presence;
    crate::install_surfaces();
    let source = "incr ::count; return x";
    let registry = tcl_registry::CommandRegistry::build_default();
    for presence in [
        Presence::Absent,
        Presence::BoundedNativeOnly,
        Presence::Present,
        Presence::Unknown,
    ] {
        let mut snapshot = entry(NativeCommandImplementation::Registry {
            identity: "incr".to_owned(),
            compiler_hook: true,
        });
        snapshot.commands[0].slot.simple = "incr".into();
        let mut return_row = snapshot.commands[0].clone();
        return_row.slot.simple = "return".into();
        return_row.token += 1;
        return_row.implementation = NativeCommandImplementation::Registry {
            identity: "return".to_owned(),
            compiler_hook: true,
        };
        snapshot.commands.push(return_row);
        snapshot.variable_observers = presence;
        select_fixture_native_point(&mut snapshot, tcl_dialect::TclVersion::V8_5);
        let frame = tcl_names::variable::VariableExecutionFrame::Procedure {
            namespace: "::".to_owned(),
            identity: "actual P".to_owned(),
        };
        let analysis = SourceCommandBindings::analyse_in_frame_with_options(
            source,
            &frame,
            tcl_lexer::LexerConfig::default(),
            registry.facts(),
            SourceAnalysisOptions {
                native_entry: Some(&snapshot),
                invocation_dialect: Some(tcl_native_model::InvocationDialect::for_version(
                    tcl_dialect::TclVersion::V8_5,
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
        let first = analysis.invocation_at_source("incr", 0);
        assert_eq!(
            first.variable_context.dynamic_traces,
            !presence.permits_no_callbacks()
        );
        assert!(
            first
                .variable_context
                .literal_value("::count", registry.facts())
                .is_none()
        );
        assert!(!first.variable_context.namespace_cells.closed);
        let next = analysis.invocation_at_source("return", 14);
        assert!(next.proved_execution_target().is_none(), "{presence:?}");
        assert!(
            matches!(
                next.native_compilation_admission_selection(),
                tcl_registry::native_compilation::NativeCompilationSelection::Inline { .. }
            ),
            "{presence:?}: observer absence does not describe incoming value objects"
        );
    }
}

#[test]
fn observer_effects_do_not_revoke_closed_compiler_admission() {
    use tcl_registry::native_compilation::NativeCompilationSelection as Selection;
    use tcl_runtime_api::native_compilation::NativeVariableObserverPresence as Presence;
    crate::install_surfaces();
    let source = "incr ::count; return x";
    let registry = tcl_registry::CommandRegistry::build_default();
    for version in [
        tcl_dialect::TclVersion::V8_4,
        tcl_dialect::TclVersion::V8_5,
        tcl_dialect::TclVersion::V8_6,
        tcl_dialect::TclVersion::V9_0,
        tcl_dialect::TclVersion::V9_1,
    ] {
        let mut snapshot = entry(NativeCommandImplementation::Registry {
            identity: "incr".to_owned(),
            compiler_hook: true,
        });
        snapshot.commands[0].slot.simple = "incr".into();
        let mut return_row = snapshot.commands[0].clone();
        return_row.slot.simple = "return".into();
        return_row.token += 1;
        return_row.implementation = NativeCommandImplementation::Registry {
            identity: "return".to_owned(),
            compiler_hook: true,
        };
        snapshot.commands.push(return_row);
        snapshot.variable_observers = Presence::Present;
        select_fixture_native_point(&mut snapshot, version);
        let frame = tcl_names::variable::VariableExecutionFrame::Procedure {
            namespace: "::".to_owned(),
            identity: "actual P".to_owned(),
        };
        let analysis = SourceCommandBindings::analyse_in_frame_with_options(
            source,
            &frame,
            tcl_lexer::LexerConfig::default(),
            registry.facts(),
            SourceAnalysisOptions {
                native_entry: Some(&snapshot),
                invocation_dialect: Some(tcl_native_model::InvocationDialect::for_version(version)),
                native_compilation: NativeCompilationContext {
                    mode: NativeCompilationMode::BytecodeObject,
                    frame: NativeCompilationFrame::ProcedureCode,
                    loop_depth: 0,
                    catch_depth: Some(0),
                },
                ..SourceAnalysisOptions::default()
            },
        );
        assert_observed_compiler_plan(&analysis, version);
    }
    let foreign = analyse(&entry(NativeCommandImplementation::Opaque));
    assert_eq!(
        foreign
            .invocation_at_source("set", 0)
            .native_compilation_admission_selection(),
        Selection::Unknown
    );
}

fn assert_observed_compiler_plan(
    analysis: &SourceCommandBindings,
    version: tcl_dialect::TclVersion,
) {
    use tcl_registry::native_compilation::NativeCompilationSelection as Selection;
    let source = "incr ::count; return x";
    let next = analysis.invocation_at_source("return", 14);
    assert_ne!(
        next.native_compilation_admission_selection(),
        Selection::Unknown,
        "{version:?}"
    );
    assert!(next.variable_context.dynamic_traces, "{version:?}");
    let segments = tcl_source::segment::segment_commands(source);
    let mut tokens = tcl_compiler::command_binding::ir::CommandTokens::from_segmented(
        &tcl_lexer::SourceMap::new(source),
        tcl_lexer::LexerConfig::default(),
        &segments[1],
    );
    analysis.stamp_original_tokens(&mut tokens);
    let dialect = tcl_native_model::InvocationDialect::for_version(version);
    let plan = tcl_compiler::registry_invocation::native_operation_selection_plan(
        &tokens,
        dialect.lexer_grammar.escapes,
        dialect.word_values,
    )
    .unwrap();
    let plan = plan.expect("closed inline admission retains its replay plan");
    assert_eq!(plan.source, "return x");
    assert_ne!(
        plan.requirements,
        [] as [tcl_runtime_api::CommandBindingIdentity; 0]
    );
    if version != tcl_dialect::TclVersion::V8_4 {
        assert!(
            tcl_compiler::registry_invocation::proved_native_inline_operation(&tokens).is_none()
        );
        assert!(next.proved_execution_target().is_none());
    }
}

#[test]
fn opaque_noop_header_selects_only_the_certified_empty_operation() {
    crate::install_surfaces();
    let mut snapshot = entry(NativeCommandImplementation::Opaque);
    snapshot.commands[0].compiler_hook =
        tcl_runtime_api::native_compilation::NativeCompilerHookPresence::Present;
    snapshot.commands[0].procedure_header =
        Some(tcl_dialect::NativeProcedureHeaderCompilation::NoOp);
    let analysis = analyse(&snapshot);
    let binding = analysis.invocation_at_source("set", 0);
    let [selected] = binding.compiled_candidates.as_slice() else {
        panic!("exact native noop operation required");
    };
    assert_eq!(
        selected.operation,
        tcl_registry::SemanticOperationId::Intrinsic(tcl_registry::IntrinsicId::ProcedureNoOp)
    );
    assert!(!selected.target.registry_backed);
    let prerequisite = selected.procedure_header_prerequisite.as_ref().unwrap();
    assert_eq!(prerequisite.token, snapshot.commands[0].token);
    assert_eq!(prerequisite.implementation_generation, u64::MAX);
    assert_eq!(prerequisite.invocation_word.as_bytes(), b"set");
    assert_eq!(prerequisite.lookup_namespace_token, 0);
    assert!(
        binding
            .variable_context
            .literal_value("x", tcl_registry::CommandRegistry::build_default().facts())
            .is_none()
    );
    assert!(!analysis.native_compilation_provider_required_at(0));
}

#[test]
fn nested_noop_keeps_the_actual_header_selected_before_argument_replacement() {
    use tcl_runtime_api::native_compilation::NativeCompilerHookPresence;
    crate::install_surfaces();
    let dialect = tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_4);
    let registry = tcl_registry::CommandRegistry::build_default();
    let mut snapshot = entry(NativeCommandImplementation::Opaque);
    snapshot.commands[0].slot.simple = "noop".into();
    snapshot.commands[0].compiler_hook = NativeCompilerHookPresence::Present;
    snapshot.commands[0].procedure_header =
        Some(tcl_dialect::NativeProcedureHeaderCompilation::NoOp);
    snapshot.frame = tcl_runtime_api::native_compilation::NativeCompilationFrame::Procedure;
    for (index, name) in ["set", "incr", "proc", "list", "return"]
        .into_iter()
        .enumerate()
    {
        let hook = registry
            .get(name)
            .unwrap()
            .native_compilation
            .and_then(|spec| spec.compiler_hook_presence(dialect))
            .unwrap();
        snapshot.commands.push(NativeCompilationBinding {
            slot: tcl_core_types::NativeByteCommandSlot::new(
                tcl_core_types::ByteNamespacePath::root(),
                name.into(),
            ),
            namespace_token: 0,
            token: 10 + index as u64,
            implementation_generation: 0,
            compiler_hook: if hook {
                NativeCompilerHookPresence::Present
            } else {
                NativeCompilerHookPresence::Absent
            },
            implementation: NativeCommandImplementation::Registry {
                identity: format!("::{name}"),
                compiler_hook: hook,
            },
            compiler: None,
            procedure_header: None,
            has_execution_trace: false,
        });
    }
    let source =
        "set value [noop [incr ::count; proc noop args {return CUSTOM}]]; list $value $::count";
    let analysis = SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::default(),
        registry.facts(),
        SourceAnalysisOptions {
            native_entry: Some(&snapshot),
            invocation_dialect: Some(dialect),
            native_compilation: NativeCompilationContext {
                mode: NativeCompilationMode::BytecodeObject,
                frame: NativeCompilationFrame::ProcedureCode,
                loop_depth: 0,
                catch_depth: Some(0),
            },
            ..SourceAnalysisOptions::default()
        },
    );
    let offset = u32::try_from(source.find("noop [").unwrap()).unwrap();
    let proof = analysis.invocation_at_source("", offset);
    assert!(
        proof
            .compiled_candidates
            .iter()
            .any(|candidate| candidate.operation
                == tcl_registry::SemanticOperationId::Intrinsic(
                    tcl_registry::IntrinsicId::ProcedureNoOp
                ))
    );
    // The original parent carrier must retain this exact nested operation.
    let segments = tcl_source::segment::segment_commands(source);
    let mut tokens = tcl_compiler::command_binding::ir::CommandTokens::from_segmented(
        &tcl_lexer::SourceMap::new(source),
        tcl_lexer::LexerConfig::default(),
        &segments[0],
    );
    analysis.stamp_original_tokens(&mut tokens);
    assert!(tokens.nested_bindings().iter().any(|(site, binding)| {
        *site == offset
            && binding
                .compiled_candidates
                .iter()
                .any(|candidate| candidate.procedure_header_prerequisite.is_some())
    }));
}

#[test]
fn traced_noop_closes_generic_compilation_but_keeps_execution_unknown() {
    use tcl_runtime_api::native_compilation::NativeCompilerHookPresence;
    crate::install_surfaces();
    let mut snapshot = entry(NativeCommandImplementation::Opaque);
    snapshot.commands[0].compiler_hook = NativeCompilerHookPresence::Present;
    snapshot.commands[0].procedure_header =
        Some(tcl_dialect::NativeProcedureHeaderCompilation::NoOp);
    snapshot.commands[0].has_execution_trace = true;
    let analysis = analyse(&snapshot);
    let binding = analysis.invocation_at_source("", 0);
    assert!(!analysis.native_compilation_provider_required_at(0));
    assert_eq!(
        binding.compiled_candidates,
        [] as [tcl_compiler::command_binding::SourceCompiledInvocationProof; 0]
    );
    assert!(binding.may_use_live_dispatch);
    assert!(binding.unknown);
    assert!(binding.proved_execution_target().is_none());
}

#[test]
fn opaque_runtime_hook_absence_closes_only_generic_compilation() {
    use tcl_runtime_api::native_compilation::NativeCompilerHookPresence;
    crate::install_surfaces();
    let mut snapshot = entry(NativeCommandImplementation::Opaque);
    snapshot.commands[0].compiler_hook = NativeCompilerHookPresence::Absent;
    let generic = analyse(&snapshot);
    assert!(!generic.native_compilation_provider_required_at(0));
    let proof = generic.invocation_at_source("set", 0);
    assert_eq!(
        proof.compiled_candidates,
        [] as [tcl_compiler::command_binding::SourceCompiledInvocationProof; 0]
    );
    assert!(
        proof
            .proved_execution_target()
            .is_some_and(|target| !target.registry_backed)
    );
    for presence in [
        NativeCompilerHookPresence::Present,
        NativeCompilerHookPresence::Unknown,
    ] {
        snapshot.commands[0].compiler_hook = presence;
        let uncertain = analyse(&snapshot);
        assert!(uncertain.native_compilation_provider_required_at(0));
        assert!(
            uncertain
                .invocation_at_source("set", 0)
                .proved_execution_target()
                .is_none()
        );
    }
}

#[test]
fn foreign_alias_hook_absence_retains_only_the_actual_wrapper() {
    use tcl_runtime_api::native_compilation::{
        NativeAliasTargetLookup, NativeCompilerHookPresence,
    };
    crate::install_surfaces();
    let mut snapshot = entry(NativeCommandImplementation::Alias {
        interpreter: NativeInterpreterIdentity {
            owner: 1,
            interpreter: 1,
        },
        target_lookup: NativeAliasTargetLookup::Global,
        words: vec!["set".into(), "parent_cell".into()],
    });
    snapshot.commands[0].compiler_hook = NativeCompilerHookPresence::Absent;
    let generic = analyse(&snapshot);
    assert!(!generic.native_compilation_provider_required_at(0));
    let proof = generic.invocation_at_source("set", 0);
    assert_eq!(
        proof.native_compilation_admission_selection(),
        tcl_registry::native_compilation::NativeCompilationSelection::Generic
    );
    let target = proof
        .proved_execution_target()
        .expect("actual installed child wrapper");
    assert!(!target.registry_backed);
    assert_eq!(
        target.prepended,
        [] as [tcl_compiler::registry_invocation::EffectiveInvocationWord; 0]
    );
    assert_eq!(target.kind, BindingKind::Command);
    assert_eq!(
        target
            .identity
            .as_ref()
            .unwrap()
            .runtime
            .unwrap()
            .interpreter,
        snapshot.interpreter
    );
    for presence in [
        NativeCompilerHookPresence::Present,
        NativeCompilerHookPresence::Unknown,
    ] {
        snapshot.commands[0].compiler_hook = presence;
        assert!(analyse(&snapshot).native_compilation_provider_required_at(0));
    }
}

#[test]
fn same_interpreter_alias_compiler_uses_its_original_wrapper_without_source_allocation() {
    use tcl_runtime_api::native_compilation::{
        NativeAliasTargetLookup, NativeCompilerHookPresence,
    };
    crate::install_surfaces();
    let mut snapshot = entry(NativeCommandImplementation::Alias {
        interpreter: NativeInterpreterIdentity {
            owner: 1,
            interpreter: 2,
        },
        target_lookup: NativeAliasTargetLookup::Global,
        words: vec!["unavailable_target".into(), "PREFIX".into()],
    });
    snapshot.commands[0].compiler_hook = NativeCompilerHookPresence::Absent;
    let source = analyse(&snapshot);
    let binding = source.invocation_at_source("set", 0);
    assert_eq!(
        binding.native_compilation_admission_selection(),
        tcl_registry::native_compilation::NativeCompilationSelection::Generic
    );
    assert!(!source.native_compilation_provider_required_at(0));
    assert!(binding.proved_execution_target().is_none());
    for presence in [
        NativeCompilerHookPresence::Present,
        NativeCompilerHookPresence::Unknown,
    ] {
        snapshot.commands[0].compiler_hook = presence;
        let source = analyse(&snapshot);
        assert_eq!(
            source
                .invocation_at_source("set", 0)
                .native_compilation_admission_selection(),
            tcl_registry::native_compilation::NativeCompilationSelection::Unknown
        );
        assert!(source.native_compilation_provider_required_at(0));
        assert!(
            source
                .invocation_at_source("set", 0)
                .proved_execution_target()
                .is_none()
        );
    }
}

#[test]
fn live_custom_slot_never_acquires_fresh_stock_identity() {
    crate::install_surfaces();
    let mut actual = entry(NativeCommandImplementation::Opaque);
    actual.commands[0].compiler_hook =
        tcl_runtime_api::native_compilation::NativeCompilerHookPresence::Absent;
    let analysis = analyse(&actual);
    let proof = analysis.invocation_at_source("set", 0);
    assert_eq!(
        proof.compiled_candidates,
        [] as [tcl_compiler::command_binding::SourceCompiledInvocationProof; 0]
    );
    assert!(
        proof
            .proved_target()
            .is_some_and(|target| !target.registry_backed)
    );
    assert!(
        proof
            .proved_execution_target()
            .is_some_and(|target| !target.registry_backed)
    );
}

#[test]
fn opaque_slot_with_unknown_hook_retains_compilation_obligation() {
    crate::install_surfaces();
    let analysis = analyse(&entry(NativeCommandImplementation::Opaque));
    let proof = analysis.invocation_at_source("set", 0);
    assert!(
        proof
            .proved_target()
            .is_some_and(|target| !target.registry_backed)
    );
    assert!(proof.proved_execution_target().is_none());
    assert!(analysis.native_compilation_provider_required_at(0));
}

#[test]
fn actual_native_hook_and_full_generation_are_retained() {
    crate::install_surfaces();
    let mut snapshot = entry(NativeCommandImplementation::Registry {
        identity: "::set".to_owned(),
        compiler_hook: true,
    });
    snapshot.commands[0].compiler =
        Some(tcl_runtime_api::native_compilation::NativeCommandCompiler {
            registry_identity: "set".to_owned(),
            ensemble: None,
        });
    select_fixture_native_point(&mut snapshot, tcl_dialect::TclVersion::V9_0);
    let analysis = analyse(&snapshot);
    let proof = analysis.invocation_at_source("set", 0);
    let target = proof.proved_execution_target().expect("actual native hook");
    assert_eq!(target.runtime_implementation_generation, Some(u64::MAX));
    assert_eq!(target.identity.as_ref().unwrap().runtime.unwrap().token, 4);
    assert!(!proof.may_use_live_dispatch);
}

#[test]
fn runtime_no_hook_and_command_observers_block_native_selection() {
    crate::install_surfaces();
    let without = analyse(&entry(NativeCommandImplementation::Registry {
        identity: "::set".to_owned(),
        compiler_hook: false,
    }));
    assert_eq!(
        without.invocation_at_source("set", 0).compiled_candidates,
        [] as [tcl_compiler::command_binding::SourceCompiledInvocationProof; 0]
    );
    let mut traced = entry(NativeCommandImplementation::Registry {
        identity: "::set".to_owned(),
        compiler_hook: true,
    });
    traced.commands[0].has_execution_trace = true;
    let proof = analyse(&traced).invocation_at_source("set", 0);
    assert_eq!(
        proof.compiled_candidates,
        [] as [tcl_compiler::command_binding::SourceCompiledInvocationProof; 0]
    );
    assert!(proof.proved_execution_target().is_none());
}

#[test]
fn live_missing_rows_do_not_fall_back_to_catalogue_bindings() {
    crate::install_surfaces();
    let mut entry = entry(NativeCommandImplementation::Opaque);
    entry.commands.clear();
    let proof = analyse(&entry).invocation_at_source("set", 0);
    assert_eq!(
        proof.targets,
        [] as [tcl_compiler::command_binding::SourceCommandTarget; 0]
    );
    assert!(proof.may_be_absent);
}
fn mapped_ensemble_entry(worker_bytes: Option<&str>) -> NativeCompilationEntry {
    use tcl_runtime_api::native_compilation::{
        NativeCommandCompiler, NativeCompilerHookPresence, NativeEnsembleCompiler,
    };
    let mut snapshot = entry(NativeCommandImplementation::Opaque);
    let public = &mut snapshot.commands[0];
    public.slot = tcl_core_types::NativeByteCommandSlot::new(
        tcl_core_types::ByteNamespacePath::root(),
        "info".into(),
    );
    public.compiler_hook = NativeCompilerHookPresence::Present;
    public.compiler = Some(NativeCommandCompiler {
        registry_identity: "info".to_owned(),
        ensemble: Some(NativeEnsembleCompiler {
            namespace_token: 0,
            map: vec![("exists".into(), vec![worker_bytes.map(Into::into)])],
            subcommands: None,
            prefixes: true,
            parameters: Vec::new(),
            unknown_handler: None,
        }),
    });
    let mut worker = public.clone();
    worker.slot = tcl_core_types::NativeByteCommandSlot::new(
        tcl_core_types::ByteNamespacePath::root(),
        "helper".into(),
    );
    worker.token = 5;
    worker.compiler_hook = NativeCompilerHookPresence::Absent;
    worker.compiler = None;
    snapshot.commands.push(worker);
    snapshot
}

fn analyse_mapped_ensemble(
    snapshot: &NativeCompilationEntry,
    version: tcl_dialect::TclVersion,
) -> SourceCommandBindings {
    analyse_mapped_ensemble_source(snapshot, version, "info exists missing")
}

fn analyse_mapped_ensemble_source(
    snapshot: &NativeCompilationEntry,
    version: tcl_dialect::TclVersion,
    source: &str,
) -> SourceCommandBindings {
    let mut snapshot = snapshot.clone();
    select_fixture_native_point(&mut snapshot, version);
    SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::default(),
        tcl_registry::CommandRegistry::build_default().facts(),
        SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::for_version(version)),
            native_entry: Some(&snapshot),
            native_compilation: NativeCompilationContext {
                mode: NativeCompilationMode::BytecodeObject,
                frame: NativeCompilationFrame::ScriptCode,
                loop_depth: 0,
                catch_depth: Some(0),
            },
            ..SourceAnalysisOptions::default()
        },
    )
}

#[test]
fn changed_ensemble_map_captures_custom_name_without_stock_semantics() {
    crate::install_surfaces();
    let snapshot = mapped_ensemble_entry(Some("::helper"));
    let analysis = analyse_mapped_ensemble(&snapshot, tcl_dialect::TclVersion::V8_6);
    assert!(!analysis.native_compilation_provider_required_at(0));
    let binding = analysis.invocation_at_source("info", 0);
    let plan = binding
        .named_invocation()
        .expect("actual compiler captures mapped name");
    assert_eq!(plan.captured_name(), "::helper");
    assert!(plan.lookup.is_none());
    assert_eq!(plan.arguments_from, 1);
    assert!(
        plan.proved_target()
            .is_some_and(|target| !target.registry_backed)
    );
    assert_eq!(
        plan.compiler_prerequisite.as_ref().unwrap().compiler,
        snapshot.commands[0].compiler.clone().unwrap()
    );
}

#[test]
fn c85_no_hook_mapped_worker_keeps_generic_public_dispatch() {
    crate::install_surfaces();
    let snapshot = mapped_ensemble_entry(Some("::helper"));
    let analysis = analyse_mapped_ensemble(&snapshot, tcl_dialect::TclVersion::V8_5);
    assert!(!analysis.native_compilation_provider_required_at(0));
    let binding = analysis.invocation_at_source("info", 0);
    assert!(binding.named_invocation().is_none());
    assert!(binding.may_use_live_dispatch);
    assert!(
        binding
            .proved_execution_target()
            .is_some_and(|target| !target.registry_backed)
    );
}

#[test]
fn relative_mapped_worker_follows_closed_namespace_misses_to_root() {
    crate::install_surfaces();
    let mut snapshot = mapped_ensemble_entry(Some("helper"));
    let mut namespace = snapshot.namespaces[0].clone();
    namespace.path = tcl_core_types::ByteNamespacePath::from_segments(["tcl", "info"]);
    namespace.token = 8;
    snapshot.namespaces.push(namespace);
    snapshot.commands[0]
        .compiler
        .as_mut()
        .unwrap()
        .ensemble
        .as_mut()
        .unwrap()
        .namespace_token = 8;
    for version in [tcl_dialect::TclVersion::V8_5, tcl_dialect::TclVersion::V8_6] {
        let analysis = analyse_mapped_ensemble(&snapshot, version);
        assert!(
            !analysis.native_compilation_provider_required_at(0),
            "{version:?}"
        );
        let binding = analysis.invocation_at_source("info", 0);
        if version == tcl_dialect::TclVersion::V8_6 {
            assert_eq!(
                binding.named_invocation().unwrap().captured_name(),
                "::helper"
            );
        } else {
            assert!(binding.named_invocation().is_none());
        }
    }
}

#[test]
fn unmaterialised_ensemble_worker_keeps_compiler_obligation() {
    crate::install_surfaces();
    let snapshot = mapped_ensemble_entry(None);
    let analysis = analyse_mapped_ensemble(&snapshot, tcl_dialect::TclVersion::V8_6);
    assert!(analysis.native_compilation_provider_required_at(0));
    assert!(
        analysis
            .invocation_at_source("info", 0)
            .named_invocation()
            .is_none()
    );
}

#[test]
fn original_registered_worker_closes_delegated_compiler_traversal() {
    use tcl_runtime_api::native_compilation::{NativeCommandCompiler, NativeCompilerHookPresence};
    crate::install_surfaces();
    let mut snapshot = mapped_ensemble_entry(Some("::tcl::info::exists"));
    let mut namespace = snapshot.namespaces[0].clone();
    namespace.path = tcl_core_types::ByteNamespacePath::from_segments(["tcl", "info"]);
    namespace.token = 8;
    snapshot.namespaces.push(namespace);
    let worker = &mut snapshot.commands[1];
    worker.slot = tcl_core_types::NativeByteCommandSlot::new(
        tcl_core_types::ByteNamespacePath::from_segments(["tcl", "info"]),
        "exists".into(),
    );
    worker.namespace_token = 8;
    worker.implementation = NativeCommandImplementation::Registry {
        identity: "tcl::info::exists".into(),
        compiler_hook: true,
    };
    worker.compiler_hook = NativeCompilerHookPresence::Present;
    worker.compiler = Some(NativeCommandCompiler {
        registry_identity: "tcl::info::exists".into(),
        ensemble: None,
    });
    for version in [
        tcl_dialect::TclVersion::V8_5,
        tcl_dialect::TclVersion::V8_6,
        tcl_dialect::TclVersion::V9_0,
        tcl_dialect::TclVersion::V9_1,
    ] {
        let analysis = analyse_mapped_ensemble(&snapshot, version);
        assert!(
            !analysis.native_compilation_provider_required_at(0),
            "{version:?}: original private compiler and map are retained"
        );
        let mut unavailable = snapshot.clone();
        unavailable.commands[1].implementation = NativeCommandImplementation::Opaque;
        unavailable.commands[1].compiler_hook = NativeCompilerHookPresence::Unknown;
        unavailable.commands[1].compiler = None;
        assert!(
            analyse_mapped_ensemble(&unavailable, version)
                .native_compilation_provider_required_at(0),
            "{version:?}: a public descriptor cannot supply the private compiler"
        );
    }
}
#[test]
fn file_named_worker_requires_original_map_and_independent_registration() {
    use tcl_runtime_api::native_compilation::{NativeCommandCompiler, NativeCompilerHookPresence};
    crate::install_surfaces();
    for member in ["exists", "dirname", "join"] {
        let private = format!("::tcl::file::{member}");
        let mut snapshot = mapped_ensemble_entry(Some(&private));
        let mut namespace = snapshot.namespaces[0].clone();
        namespace.path = tcl_core_types::ByteNamespacePath::from_segments(["tcl", "file"]);
        namespace.token = 8;
        snapshot.namespaces.push(namespace);
        let public = &mut snapshot.commands[0];
        public.slot.simple = "file".into();
        public.implementation = NativeCommandImplementation::Registry {
            identity: "file".into(),
            compiler_hook: true,
        };
        let compiler = public.compiler.as_mut().unwrap();
        compiler.registry_identity = "file".into();
        let ensemble = compiler.ensemble.as_mut().unwrap();
        ensemble.namespace_token = 8;
        ensemble.map[0].0 = member.into();
        let worker = &mut snapshot.commands[1];
        worker.slot = tcl_core_types::NativeByteCommandSlot::new(
            tcl_core_types::ByteNamespacePath::from_segments(["tcl", "file"]),
            member.into(),
        );
        worker.namespace_token = 8;
        worker.implementation = NativeCommandImplementation::Registry {
            identity: private.clone(),
            compiler_hook: true,
        };
        worker.compiler_hook = NativeCompilerHookPresence::Present;
        worker.compiler = Some(NativeCommandCompiler {
            registry_identity: private.clone(),
            ensemble: None,
        });
        let source = format!("file {member} missing");
        for version in [
            tcl_dialect::TclVersion::V8_6,
            tcl_dialect::TclVersion::V9_0,
            tcl_dialect::TclVersion::V9_1,
        ] {
            let analysis = analyse_mapped_ensemble_source(&snapshot, version, &source);
            assert!(
                !analysis.native_compilation_provider_required_at(0),
                "{version:?}/{member}"
            );
            assert_eq!(
                analysis
                    .invocation_at_source("file", 0)
                    .named_invocation()
                    .unwrap()
                    .captured_name(),
                private
            );
            let mut unknown = snapshot.clone();
            unknown.commands[1].implementation = NativeCommandImplementation::Opaque;
            unknown.commands[1].compiler_hook = NativeCompilerHookPresence::Unknown;
            unknown.commands[1].compiler = None;
            assert!(
                analyse_mapped_ensemble_source(&unknown, version, &source)
                    .native_compilation_provider_required_at(0),
                "{version:?}/{member}: original public map cannot supply worker registration"
            );
        }
    }
}

#[test]
fn actual_disabled_inline_compilation_keeps_generic_unknown_handler() {
    crate::install_surfaces();
    let mut snapshot = entry(NativeCommandImplementation::Opaque);
    snapshot.inline_compilation_disabled = true;
    let analysis = analyse(&snapshot);
    assert!(!analysis.native_compilation_provider_required_at(0));
    let binding = analysis.invocation_at_source("set", 0);
    assert!(binding.may_use_live_dispatch);
    assert_eq!(
        binding.compiled_candidates,
        [] as [tcl_compiler::command_binding::SourceCompiledInvocationProof; 0]
    );
    assert_eq!(
        binding.native_compilation_admission_selection(),
        tcl_registry::native_compilation::NativeCompilationSelection::Generic
    );
    assert!(
        binding
            .proved_execution_target()
            .is_some_and(|target| !target.registry_backed)
    );
}
#[test]
fn mapped_alias_compiler_captures_the_wrapper_name_and_keeps_its_prefix() {
    crate::install_surfaces();
    let mut snapshot = mapped_ensemble_entry(Some("::helper"));
    let mut terminal = snapshot.commands[1].clone();
    terminal.slot = tcl_core_types::NativeByteCommandSlot::new(
        tcl_core_types::ByteNamespacePath::root(),
        "target".into(),
    );
    terminal.token = 6;
    snapshot.commands[1].implementation = NativeCommandImplementation::Alias {
        interpreter: snapshot.interpreter,
        target_lookup: tcl_runtime_api::native_compilation::NativeAliasTargetLookup::Global,
        words: vec!["::target".into(), "PREFIX".into()],
    };
    snapshot.commands.push(terminal);
    let analysis = analyse_mapped_ensemble(&snapshot, tcl_dialect::TclVersion::V8_6);
    assert!(!analysis.native_compilation_provider_required_at(0));
    let binding = analysis.invocation_at_source("info", 0);
    let named = binding
        .named_invocation()
        .expect("captures actual mapped alias wrapper");
    assert_eq!(named.captured_name(), "::helper");
    let target = named
        .proved_target()
        .expect("late alias target remains precise");
    assert_eq!(target.command, "::target");
    assert_eq!(
        target.prepended,
        [
            tcl_compiler::registry_invocation::EffectiveInvocationWord::Literal(
                "PREFIX".to_owned()
            )
        ]
    );
}

#[test]
fn native_colon_context_lookup_does_not_publish_a_global_source_alias() {
    use tcl_compiler::command_binding::SourceCommandSlotPresence as Presence;
    use tcl_core_types::{ByteNamespacePath, NativeByteCommandSlot};
    use tcl_runtime_api::native_compilation::NativeCompilerHookPresence;
    crate::install_surfaces();
    for version in tcl_dialect::TclVersion::ALL {
        let mut snapshot = entry(NativeCommandImplementation::Registry {
            identity: "set".to_owned(),
            compiler_hook: false,
        });
        select_fixture_native_point(&mut snapshot, version);
        let path = ByteNamespacePath::from_segments([b":".as_slice()]);
        snapshot.current_namespace = 1;
        snapshot.frame = tcl_runtime_api::native_compilation::NativeCompilationFrame::Namespace;
        let mut namespace = snapshot.namespaces[0].clone();
        namespace.path = path.clone();
        namespace.token = 1;
        snapshot.namespaces.push(namespace);
        let mut command = snapshot.commands[0].clone();
        command.slot = NativeByteCommandSlot::new(path, "p".into());
        command.namespace_token = 1;
        command.token = 5;
        command.compiler_hook = NativeCompilerHookPresence::Absent;
        snapshot.commands.push(command);
        assert_eq!(
            snapshot
                .lookup_command_bytes(1, b"p")
                .unwrap()
                .unwrap()
                .token,
            5
        );
        assert!(
            snapshot
                .lookup_command_bytes(1, b":::::p")
                .unwrap()
                .is_none()
        );
        let analysis = SourceCommandBindings::analyse_in_namespace_with_options(
            "p x 1",
            ":::",
            tcl_lexer::LexerConfig::default(),
            tcl_registry::CommandRegistry::build_default().facts(),
            SourceAnalysisOptions {
                native_entry: Some(&snapshot),
                native_compilation: NativeCompilationContext {
                    mode: NativeCompilationMode::BytecodeObject,
                    frame: NativeCompilationFrame::ScriptCode,
                    loop_depth: 0,
                    catch_depth: Some(0),
                },
                ..SourceAnalysisOptions::default()
            },
        );
        let local = analysis.invocation_at_source("p", 0);
        assert_eq!(
            local.selected_slot_presence(),
            Presence::present(),
            "{version:?}"
        );
        assert_eq!(
            local.lookup_command_word(":::::p").selected_slot_presence(),
            Presence::absent(),
            "{version:?}"
        );
        assert!(
            !analysis.native_compilation_provider_required_at(0),
            "{version:?}"
        );
    }
}

#[test]
fn original_captured_named_admission_preserves_source_and_unknown_axes() {
    crate::install_surfaces();
    let source = "info exists missing";
    let snapshot = mapped_ensemble_entry(Some("::helper"));
    for version in [
        tcl_dialect::TclVersion::V8_6,
        tcl_dialect::TclVersion::V9_0,
        tcl_dialect::TclVersion::V9_1,
    ] {
        let analysis = analyse_mapped_ensemble_source(&snapshot, version, source);
        let segments = tcl_source::segment::segment_commands(source);
        let mut tokens = tcl_compiler::command_binding::ir::CommandTokens::from_segmented(
            &tcl_lexer::SourceMap::new(source),
            tcl_lexer::LexerConfig::default(),
            &segments[0],
        );
        analysis.stamp_original_tokens(&mut tokens);
        let binding = tokens.source_binding().unwrap();
        // A mutable captured name is not a static registry selection.
        assert_eq!(
            binding.native_compilation_admission_selection(),
            tcl_registry::native_compilation::NativeCompilationSelection::Unknown
        );
        let original = binding.original_named_compiler_admission(&tokens).unwrap();
        assert_eq!(original.captured_name(), "::helper");
        assert!(original.lookup.is_none());
        assert!(binding.admitted_inline_invocation().is_none());

        let mut rewritten = tokens.clone();
        rewritten.argv_texts[1] = "commands".to_owned();
        assert!(
            binding
                .original_named_compiler_admission(&rewritten)
                .is_none()
        );
    }
    let analysis = analyse_mapped_ensemble_source(&snapshot, tcl_dialect::TclVersion::V8_5, source);
    assert_eq!(
        analysis
            .invocation_at_source("info", 0)
            .native_compilation_admission_selection(),
        tcl_registry::native_compilation::NativeCompilationSelection::Generic
    );
}

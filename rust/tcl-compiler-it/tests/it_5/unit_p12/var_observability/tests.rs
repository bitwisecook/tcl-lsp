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

//! Moved from `tcl-compiler/src/var_observability.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::ir::Statement;
use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::var_observability::*;
use tcl_registry::CommandRegistry;
use tcl_registry::StateTransition;
use tcl_registry::VariableAliasTarget;

fn registry() -> std::sync::Arc<CommandRegistry> {
    tcl_registry::model::ingress::static_context_for("tcl8.6")
        .commands()
        .clone()
}

fn cu(src: &str) -> CompilationUnit {
    CompilationUnit::build_for(src, registry().facts(), false)
}

#[test]
fn global_marks_following_accesses_only() {
    crate::install_surfaces();
    // `set x 1` (private) then `global g` → only g is flagged, and
    // only from the `global` onward.
    let c = cu("proc ::p {} { set x 1\nglobal g\nset g 2 }");
    let fu = c.function("::p").unwrap();
    let reg = registry();
    let obs = analyse_var_observability(&fu.cfg, reg.facts());
    let entry = fu.cfg.entry;
    // x is never aliased.
    assert!(!obs.is_escaping_at(entry, 3, "x"));
    // g is GLOBAL-aliased after the `global` declaration.
    assert!(obs.flag_at(entry, 3, "g").contains(EscapeFlag::GLOBAL));
    assert!(obs.escaping_var_names().contains("g"));
    assert!(!obs.escaping_var_names().contains("x"));
}

#[test]
fn variable_marks_namespace_alias() {
    crate::install_surfaces();
    let c = cu("proc ::p {} { variable v\nset v 1 }");
    let fu = c.function("::p").unwrap();
    let reg = registry();
    let obs = analyse_var_observability(&fu.cfg, reg.facts());
    assert!(
        obs.flag_at(fu.cfg.entry, 2, "v")
            .contains(EscapeFlag::NAMESPACE)
    );
    assert!(obs.flag_at(fu.cfg.entry, 2, "v").writes_outer_scope());
}

#[test]
fn a_root_my_spelling_does_not_supply_a_receiver_alias_hazard() {
    crate::install_surfaces();
    let unit = cu("proc p {} {my variable x; set x 1}");
    let registry = registry();
    let observability =
        analyse_var_observability(&unit.function("::p").unwrap().cfg, registry.facts());
    assert!(!observability.escaping_var_names().contains("x"));
}

#[test]
fn receiver_method_trace_is_a_may_hazard_without_normal_registration() {
    crate::install_surfaces();
    let unit = cu("oo::class create C {method m {} {trace add variable v write cb}}");
    let reg = registry();
    let method = unit.ir_module.methods.values().next().unwrap();
    let tokens = method
        .body
        .statements
        .iter()
        .find_map(Statement::tokens)
        .unwrap();
    let footprint = tcl_compiler::registry_invocation::possible_variable_trace_transitions(
        reg.facts(),
        None,
        tokens,
    )
    .expect("retained stock trace candidate");
    assert!(footprint.unknown_residual());
    assert_eq!(footprint.transitions().count(), 1);
    assert!(
        tcl_compiler::registry_invocation::normal_transfer_invocation(reg.facts(), None, tokens)
            .is_none()
    );
    assert!(unit.ir_module.traced_variables.contains("v"));
}

#[test]
fn replaced_absolute_trace_cannot_donate_method_observer_metadata() {
    crate::install_surfaces();
    let unit = cu(
        "proc ::trace args {}; oo::class create C {method m {} {::trace add variable v write cb}}",
    );
    let reg = registry();
    let method = unit.ir_module.methods.values().next().unwrap();
    let tokens = method
        .body
        .statements
        .iter()
        .find_map(Statement::tokens)
        .unwrap();
    let footprint = tcl_compiler::registry_invocation::possible_variable_trace_transitions(
        reg.facts(),
        None,
        tokens,
    )
    .expect("document implementation remains an opaque candidate");
    assert_eq!(footprint.transitions().count(), 0);
    assert!(footprint.unknown_residual());
    assert!(!unit.ir_module.traced_variables.contains("v"));
}

#[test]
fn trace_marks_observable() {
    crate::install_surfaces();
    let c = cu("proc ::p {} { trace add variable t write cb\nset t 1 }");
    let fu = c.function("::p").unwrap();
    let reg = registry();
    let obs = analyse_var_observability(&fu.cfg, reg.facts());
    assert!(obs.is_traced_at(fu.cfg.entry, 2, "t"));
    assert!(obs.escaping_var_names().contains("t"));
    assert!(obs.traced_var_names().contains("t"));
}

#[test]
fn exception_edge_join_retains_proved_alias_and_trace_transitions() {
    crate::install_surfaces();
    let unit = cu("proc p {} {trace add variable t write cb; global g; error boom}");
    let mut graph = unit.function("::p").unwrap().cfg.clone();
    let handler = graph.intern_block("observer_exception_handler");
    let origins: Vec<_> = graph.blocks.keys().copied().collect();
    graph.blocks.insert(
        handler,
        tcl_compiler::command_binding::cfg::Block::new("observer_exception_handler"),
    );
    graph
        .exception_edges
        .extend(origins.iter().map(|&origin| (origin, handler)));
    let reg = registry();
    let observations = analyse_var_observability(&graph, reg.facts());
    assert!(observations.is_traced_at(handler, 0, "t"));
    assert!(
        observations
            .flag_at(handler, 0, "g")
            .contains(EscapeFlag::GLOBAL)
    );
}

#[test]
fn try_handler_joins_trace_and_alias_state_from_exception_edge() {
    crate::install_surfaces();
    // The body may fail before or after either registry-described state
    // transition.  A handler access must therefore retain both hazards;
    // treating it as a private, untraced local could authorise an invalid
    // load/store elimination.
    let source = "proc ::p {} {\n try {\n  trace add variable t write cb\n  global g\n  error boom\n } on error {} {\n  set t 1\n  set g 2\n }\n}";
    let c = cu(source);
    let fu = c.function("::p").unwrap();
    let handler = fu
        .cfg
        .blocks
        .iter()
        .find_map(|(&id, block)| {
            block
                .statements
                .iter()
                .any(|statement| {
                    let span = statement.span();
                    source
                        .get(span.start() as usize..span.end() as usize)
                        .is_some_and(|text| text.starts_with("set t 1"))
                })
                .then_some(id)
        })
        .expect("entered handler store retains its authored source");
    let mut exceptional_path: Vec<_> = fu
        .cfg
        .exception_edges
        .iter()
        .map(|&(_, target)| target)
        .collect();
    let mut visited = std::collections::HashSet::new();
    while let Some(block) = exceptional_path.pop() {
        if visited.insert(block) {
            exceptional_path.extend(fu.cfg.block_successors(block));
        }
    }
    assert!(
        visited.contains(&handler),
        "the entered handler must be reachable from a captured exceptional edge"
    );

    let reg = registry();
    let obs = analyse_var_observability(&fu.cfg, reg.facts());
    assert!(
        obs.is_traced_at(handler, 0, "t"),
        "handler access must remain trace-observable"
    );
    assert!(
        obs.flag_at(handler, 0, "g").contains(EscapeFlag::GLOBAL),
        "handler access must retain the global alias"
    );
}

/// [`VarObservability::traced_var_names`] narrows `escaping_var_names`
/// to the trace owner's names alone — a plain alias with no trace (`global g`)
/// must not appear in it, even though it does appear in the broader
/// `escaping_var_names` set.
#[test]
fn traced_var_names_excludes_untraced_aliases() {
    crate::install_surfaces();
    let c = cu("proc ::p {} { global g\nset g 1\ntrace add variable t write cb\nset t 1 }");
    let fu = c.function("::p").unwrap();
    let reg = registry();
    let obs = analyse_var_observability(&fu.cfg, reg.facts());
    assert!(obs.escaping_var_names().contains("g"));
    assert!(obs.escaping_var_names().contains("t"));
    assert!(
        !obs.traced_var_names().contains("g"),
        "an untraced global alias must not appear in traced_var_names"
    );
    assert!(obs.traced_var_names().contains("t"));
}

#[test]
fn legacy_trace_variable_form_marks_observable() {
    crate::install_surfaces();
    // The deprecated `trace variable name ops command` spelling (8.4-8.6
    // only) must mark the target the same as the modern `trace add
    // variable` form — no per-form gap in the registry-driven query.
    let c = cu("proc ::p {} { trace variable t w cb\nset t 1 }");
    let fu = c.function("::p").unwrap();
    let reg = registry();
    let obs = analyse_var_observability(&fu.cfg, reg.facts());
    assert!(obs.is_traced_at(fu.cfg.entry, 2, "t"));
    assert!(obs.escaping_var_names().contains("t"));
}

#[test]
fn trace_through_interp_alias_marks_observable() {
    crate::install_surfaces();
    // `interp alias {} tracer {} trace` means `tracer add variable ...`
    // is really a `trace add variable ...` call — `stmt_gen` must key
    // off the canonical (alias-resolved) command name when locating the
    // trace-target argument, not the source-surface `tracer` spelling.
    let c = cu(
        "interp alias {} tracer {} trace\nproc ::p {} { tracer add variable t write cb\nset t 1 }",
    );
    let fu = c.function("::p").unwrap();
    let reg = registry();
    let obs = analyse_var_observability(&fu.cfg, reg.facts());
    assert!(obs.is_traced_at(fu.cfg.entry, 2, "t"));
    assert!(obs.escaping_var_names().contains("t"));
}

#[test]
fn trace_add_execution_does_not_mark_a_variable() {
    crate::install_surfaces();
    // `trace add execution` targets a *command* name, not a variable —
    // must not spuriously flag its target as a traced variable.
    let c = cu("proc ::p {} { trace add execution foo enter cb\nset foo 1 }");
    let fu = c.function("::p").unwrap();
    let reg = registry();
    let obs = analyse_var_observability(&fu.cfg, reg.facts());
    assert!(!obs.is_traced_at(fu.cfg.entry, 2, "foo"));
}

#[test]
fn upvar_level_zero_is_global_other_is_caller() {
    crate::install_surfaces();
    let reg = registry();
    let c0 = cu("proc ::p {} { upvar #0 g loc }");
    let f0 = c0.function("::p").unwrap();
    let o0 = analyse_var_observability(&f0.cfg, reg.facts());
    assert!(
        o0.flag_at(f0.cfg.entry, 1, "loc")
            .contains(EscapeFlag::GLOBAL)
    );

    let c1 = cu("proc ::p {} { upvar 1 caller loc }");
    let f1 = c1.function("::p").unwrap();
    let o1 = analyse_var_observability(&f1.cfg, reg.facts());
    let f = o1.flag_at(f1.cfg.entry, 1, "loc");
    assert!(f.contains(EscapeFlag::UPVAR));
    assert!(f.aliased());
    assert!(
        !f.writes_outer_scope(),
        "caller-frame upvar is not outer-scope"
    );
}

#[test]
fn private_local_has_no_flags() {
    crate::install_surfaces();
    let c = cu("proc ::p {} { set x 1\nset y $x }");
    let fu = c.function("::p").unwrap();
    let reg = registry();
    let obs = analyse_var_observability(&fu.cfg, reg.facts());
    assert!(obs.escaping_var_names().is_empty());
    assert!(EscapeFlag::empty().is_empty());
}
#[test]
fn module_global_advice_withholds_stale_profile_and_lexer_input() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // This is MAY source exposure, not a completed global link or a closed inventory.
    let current =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(&current),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_with_analysis_input(
        "proc writer {} {global shared; set shared VALUE}",
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: current.commands().facts(),
            defer_top_level: false,
            config: input.lexer_config(),
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        None,
        &input,
    );
    assert!(
        scan_module_global_names(&unit.ir_module, current.commands().facts()).contains("shared")
    );
    let mut wrong_profile = unit.ir_module.clone();
    wrong_profile.dialect_profile = tcl_dialect::DialectProfile::find("tcl8.6");
    let mut wrong_config = unit.ir_module.clone();
    wrong_config.lexer_config.strict_quoting = !wrong_config.lexer_config.strict_quoting;
    for module in [wrong_profile, wrong_config] {
        assert_eq!(module.source_metadata_input.as_ref(), Some(&input));
        assert!(scan_module_global_names(&module, current.commands().facts()).is_empty());
    }
}

#[test]
fn scan_module_global_names_finds_proc_body_global() {
    crate::install_surfaces();
    let c = cu("proc ::p {} { global n\nset n 2 }");
    let names = scan_module_global_names(&c.ir_module, registry().facts());
    assert!(names.contains("n"), "{names:?}");
}

#[test]
fn scan_module_global_names_ignores_local_and_namespace_vars() {
    crate::install_surfaces();
    let c = cu("proc ::p {} { set x 1\nvariable v\nset v 2 }");
    let names = scan_module_global_names(&c.ir_module, registry().facts());
    assert!(names.is_empty(), "{names:?}");
}

#[test]
fn scan_module_global_names_finds_declaration_nested_in_if() {
    crate::install_surfaces();
    // A `global` declaration buried inside a conditional body must still
    // be found — the scan is flow-insensitive (any occurrence counts).
    let c = cu("proc ::p {} { if {1} { global n\nset n 2 } }");
    let names = scan_module_global_names(&c.ir_module, registry().facts());
    assert!(names.contains("n"), "{names:?}");
}

#[test]
fn scan_module_global_names_finds_declaration_in_method_body() {
    crate::install_surfaces();
    let c = cu("oo::class create C {\n method m {} { global n\nset n 2 }\n}");
    let names = scan_module_global_names(&c.ir_module, registry().facts());
    assert!(
        names.contains("n"),
        "{names:?}; methods: {:?}",
        c.ir_module
            .methods
            .iter()
            .map(|(name, method)| (
                name,
                method
                    .body
                    .statements
                    .iter()
                    .map(|statement| (
                        statement.span(),
                        statement.tokens().map(|tokens| (
                            tokens.source_binding().map(|binding| (
                                binding.variable_frame.clone(),
                                binding
                                    .execution_targets()
                                    .map(|target| target.command.clone())
                                    .collect::<Vec<_>>(),
                                binding.execution_is_unknown(),
                            )),
                            tokens.argv_texts.clone(),
                        ))
                    ))
                    .collect::<Vec<_>>()
            ))
            .collect::<Vec<_>>()
    );
}

#[test]
fn global_frame_noop_declaration_does_not_invent_a_local_alias() {
    crate::install_surfaces();
    let source = "set n 4; proc helper {} {uplevel #0 {global n; set n 17}}; helper; puts $n";
    let unit = cu(source);
    // Native global is inactive in the selected global frame. The actual
    // outward store is tracked by the canonical cell owner independently.
    assert!(scan_module_global_names(&unit.ir_module, registry().facts()).is_empty());
    let folds = tcl_compiler::optimiser::optimise_raw_for_profile(
        source,
        registry().facts(),
        registry().profile(),
    );
    assert!(!folds.iter().any(|edit| edit.replacement.contains("puts 4")));
}

// Custom Registry alias facts distinguish supplied metadata from the stock catalogue.

/// The `global`-shaped alias fact, declared by a command no shipped
/// `tcl8.6` registry knows: argument 0 becomes a local alias of the
/// same-named global cell.
///
/// Authored as registry data, per the registry rule — nothing in
/// `scan_module_global_names` knows this command's name.
fn overlay_alias_transitions(
    arguments: tcl_registry::InvocationArguments<'_>,
) -> tcl_registry::StateTransitions {
    let mut transitions = tcl_registry::StateTransitions::default();
    if let Some(variable) = tcl_registry::TransitionSubject::from_argument(arguments, 0) {
        transitions.push(StateTransition::VariableCellAlias(
            tcl_registry::VariableCellAliasTransition {
                destination: tcl_registry::VariableAliasDestination::CurrentNamespaceOrLocal,
                local: variable.clone(),
                target: VariableAliasTarget::Global { variable },
                writes_value: false,
                words: tcl_registry::AliasWords::same(0),
            },
        ));
    }
    transitions
}

/// A one-command overlay spec named `bindglobal`, available on `surface`.
fn overlay_alias_spec(
    surface: &'static [tcl_dialect::model::SpecSurface],
) -> tcl_registry::CommandSpec {
    tcl_registry::CommandSpec {
        name: "bindglobal",
        surface: Some(surface),
        arity: tcl_registry::Arity::any(),
        native_compilation: Some(tcl_registry::native_compilation::NativeCompilationSpec {
            grammar: tcl_registry::native_compilation::NativeCompilationGrammar::NoHook,
            operation: tcl_registry::SemanticOperationId::Invoke,
            body: tcl_registry::native_compilation::NativeBodyCompilation::Direct,
        }),
        arg_roles: &[(0, tcl_registry::ArgRole::VarWrite)],
        assigns_variable_at: Some(0),
        state_transitions: tcl_registry::knowledge::Knowledge::Partial(
            tcl_registry::StateTransitionDescriptor {
                logical_source_resolver: None,
                success_resolver: None,
                resolver: Some(overlay_alias_transitions),
                ..tcl_registry::StateTransitionDescriptor::EMPTY
            },
        ),
        ..tcl_registry::CommandSpec::DEFAULT
    }
}

/// `dialect`'s cached registry plus the `bindglobal` overlay, keyed so the
/// two surfaces never share a cache generation.
fn overlay_registry(
    dialect: &str,
    key: u64,
    surface: &'static [tcl_dialect::model::SpecSurface],
) -> std::sync::Arc<CommandRegistry> {
    let profile = tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile();
    tcl_registry::registry_for_profile_with_overlay(profile, key, move |registry| {
        registry.insert(overlay_alias_spec(surface));
    })
}

/// The module the tests scan: a procedure aliases the top level's `n`
/// through the overlay command, then reassigns it. A scan that misses
/// `n` tells the top-level SCCP build `n` never escapes, which licenses
/// folding the final read to the stale literal `1`.
const OVERLAY_SOURCE: &str =
    "set g 4\nproc helper {} { bindglobal g\nset g 17 }\nhelper\nputs $g\n";

#[test]
fn scan_uses_the_callers_registry_not_a_default_one() {
    crate::install_surfaces();
    // Availability everywhere, so only "which registry" can explain a
    // difference.
    let reg = overlay_registry(
        "tcl9.0",
        0x1788_0001,
        tcl_dialect::model::SpecSurface::ALL_TCL,
    );
    let c = CompilationUnit::build_for(OVERLAY_SOURCE, reg.facts(), false);

    let names = scan_module_global_names(&c.ir_module, reg.facts());
    assert!(
        names.contains("g"),
        "the caller's registry declares `bindglobal`'s global alias, so `g` \
         must escape: {names:?}",
    );

    // Control: the registry the defect hardcoded cannot see this
    // command at all, so it answers the unsound empty set. This is the
    // difference the test turns on.
    let baseline = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let baseline_names = scan_module_global_names(&c.ir_module, baseline.facts());
    assert!(
        !baseline_names.contains("g"),
        "control: a plain tcl8.6 registry must not know `bindglobal`: {baseline_names:?}",
    );
}

#[test]
fn scan_follows_the_resolved_release_profile() {
    crate::install_surfaces();
    // The same authored transition, gated to Tcl 9.0+. The scan must
    // answer per the release the unit resolved to.
    let on = overlay_registry(
        "tcl9.0",
        0x1788_0002,
        tcl_dialect::model::SpecSurface::TCL90_PLUS,
    );
    let off = overlay_registry(
        "tcl8.6",
        0x1788_0002,
        tcl_dialect::model::SpecSurface::TCL90_PLUS,
    );

    let on_unit = CompilationUnit::build_for(OVERLAY_SOURCE, on.facts(), false);
    let on_names = scan_module_global_names(&on_unit.ir_module, on.facts());
    assert!(
        on_names.contains("g"),
        "tcl9.0 is inside the declared surface, so `g` escapes: {on_names:?}",
    );

    let off_unit = CompilationUnit::build_for(OVERLAY_SOURCE, off.facts(), false);
    let off_names = scan_module_global_names(&off_unit.ir_module, off.facts());
    assert!(
        !off_names.contains("g"),
        "tcl8.6 is outside the declared surface, so nothing aliases `g`: {off_names:?}",
    );
}

#[test]
fn scan_default_tcl9_behaviour_is_unchanged() {
    crate::install_surfaces();
    // The shipped answer for plain `global` is release-invariant: the
    // threading must not move Tcl 9.0.4 (or any other profile) off it.
    let src = "set n 1\nproc ::p {} { global n\nset n 2 }\np\nputs $n";
    for dialect in [
        "tcl9.0",
        "tcl9.1",
        "tcl8.6",
        "tcl8.5",
        "tcl8.4",
        "f5-irules",
    ] {
        let reg = tcl_registry::model::ingress::static_context_for(dialect).commands();
        let c = CompilationUnit::build_for(src, reg.facts(), false);
        let names = scan_module_global_names(&c.ir_module, reg.facts());
        assert!(names.contains("n"), "{dialect}: {names:?}");
        assert_eq!(names.len(), 1, "{dialect}: {names:?}");
    }
}

/// Caller 1 — `CompilationUnit`'s `ModuleWideFacts`. The top-level SCCP
/// lattice must treat `g` as externally mutable because the *registry*
/// says `bindglobal` aliases it, the same protection
/// `top_level_var_touched_by_callee_global_is_overdefined` pins for the
/// core `global` command.
#[test]
fn top_level_sccp_respects_a_registry_declared_alias() {
    crate::install_surfaces();
    let reg = overlay_registry(
        "tcl9.0",
        0x1788_0001,
        tcl_dialect::model::SpecSurface::ALL_TCL,
    );
    let cu = CompilationUnit::build_for(OVERLAY_SOURCE, reg.facts(), false);
    let read = cu.top_level.ssa.blocks.iter().find_map(|(&block, body)| {
        body.statements
            .iter()
            .enumerate()
            .find_map(|(index, statement)| {
                let Statement::Call {
                    command,
                    tokens: Some(tokens),
                    ..
                } = &statement.statement
                else {
                    return None;
                };
                if command.trim_start_matches(':') != "puts" {
                    return None;
                }
                tcl_compiler::ssa::SsaSourceView::at_statement(&cu.top_level.ssa, block, index)
                    .read_word(tokens.words().get(1)?)
            })
    });
    if let Some(reference) = read
        && let Some(version) = reference.version
    {
        assert_ne!(
            cu.top_level.sccp.values.get(&(reference.symbol, version)),
            Some(&tcl_values::lattice::LatticeValue::Const(
                tcl_values::lattice::ConstValue::int(4)
            )),
            "the actual callee mutation must withdraw the old global value",
        );
    }
}

/// Caller 2 — `optimiser::propagation::run`. Its own
/// `top_level_extra_escaping` must come from the unit's registry, or the
/// pass proposes rewriting `puts $g` to the stale literal `puts 4`.
#[test]
fn propagation_does_not_fold_a_registry_declared_alias_target() {
    crate::install_surfaces();
    let reg = overlay_registry(
        "tcl9.0",
        0x1788_0001,
        tcl_dialect::model::SpecSurface::ALL_TCL,
    );
    let profile = tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
    let folds: Vec<_> = tcl_compiler::optimiser::optimise_raw_for_profile(
        OVERLAY_SOURCE,
        reg.facts(),
        Some(profile),
    )
    .into_iter()
    .filter(|o| matches!(o.code.as_str(), "O100" | "O102"))
    .map(|o| (o.code.to_string(), o.span.start(), o.replacement))
    .collect();
    assert!(
        folds.is_empty(),
        "`g` may be reassigned through the registry-declared alias, so the \
         final read must not be forwarded: {folds:?}",
    );

    // Control: a registry without that command has no reason to hold
    // back, and does propose the (for this unit, wrong) literal — so the
    // assertion above is about the registry, not about propagation
    // happening to be silent here.
    let baseline = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    let baseline_folds: Vec<_> = tcl_compiler::optimiser::optimise_raw_for_profile(
        "set g 4; puts $g",
        baseline.facts(),
        Some(profile),
    )
    .into_iter()
    .filter(|o| matches!(o.code.as_str(), "O100" | "O102"))
    .collect();
    assert!(
        !baseline_folds.is_empty(),
        "control: an unmodified global value remains eligible for forwarding",
    );
}

/// A `global` an arm of an opaque `switch` holds binds its name in this
/// frame whenever that arm runs, and the arms stay inside the statement:
/// the name is marked from the switch on, and a name no arm binds is not.
#[test]
fn a_global_bound_in_an_opaque_switch_arm_marks_the_name() {
    crate::install_surfaces();
    let c =
        cu("proc ::p {s} { set x 1\nswitch -glob -- $s { q* { global g; set g 2 } }\nputs $g }");
    let fu = c.function("::p").unwrap();
    let reg = registry();
    let obs = analyse_var_observability(&fu.cfg, reg.facts());
    assert!(obs.escaping_var_names().contains("g"));
    assert!(!obs.escaping_var_names().contains("x"));
}

#[test]
fn my_variable_marks_namespace_alias() {
    crate::install_surfaces();
    // `my variable x` (TclOO) binds an instance variable into the method
    // scope. The generic receiver inventory supplies a May namespace
    // hazard without certifying one instance's physical alias.
    let c = cu("oo::class create C {method p {} {my variable x; set x 1}}");
    let (id, _) = c.ir_module.methods.unique_display("::C::p").unwrap();
    let fu = c.methods.get(&id).unwrap();
    let reg = registry();
    let obs = analyse_var_observability(&fu.cfg, reg.facts());
    assert!(
        obs.flag_at(fu.cfg.entry, 2, "x")
            .contains(EscapeFlag::NAMESPACE),
        "my variable x should mark x as a namespace alias"
    );
    assert!(obs.escaping_var_names().contains("x"));
}

#[test]
fn a_receiver_variable_override_does_not_inherit_builtin_alias_hazards() {
    crate::install_surfaces();
    let unit = cu(
        "oo::class create C {method variable args {return NOOP}; method p {} {my variable x; set x 1}}",
    );
    let (id, _) = unit.ir_module.methods.unique_display("::C::p").unwrap();
    let method = unit.methods.get(&id).unwrap();
    let registry = registry();
    let observability = analyse_var_observability(&method.cfg, registry.facts());
    assert!(!observability.escaping_var_names().contains("x"));
}

#[test]
fn literal_dollar_alias_names_remain_distinct() {
    crate::install_surfaces();
    let c = cu("proc p {} {global {$g}; set {$g} VALUE; set g LOCAL}");
    let function = c.function("::p").unwrap();
    let reg = registry();
    let observations = analyse_var_observability(&function.cfg, reg.facts());
    assert!(observations.escaping_var_names().contains("$g"));
    assert!(!observations.escaping_var_names().contains("g"));
}

#[test]
fn retained_availability_survives_observability_point_replay() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // One original Logical body and command store, two availability inputs.
    // These source hazards certify no Native link, frame or trace table.
    let mut registry = CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    registry.insert(tcl_registry::CommandSpec {
        name: "gated-global",
        surface: registry.get("dict").unwrap().surface,
        ..registry.get("global").unwrap().clone()
    });
    let registry = std::sync::Arc::new(registry);
    let compilation = CompilationUnit::build_for(
        "proc p {} {gated-global {$g}; set {$g} VALUE}",
        registry.facts(),
        false,
    );
    let function = compilation.function("::p").unwrap();
    for (environment, available) in [("tcl8.4", false), ("tcl9.0", true)] {
        let context = tcl_registry::model::ingress::static_context_for(environment)
            .with_command_store(std::sync::Arc::clone(&registry));
        let observations = analyse_var_observability_with_metadata_context(
            &function.cfg,
            registry.facts(),
            Some((&context).into()),
        );
        assert_eq!(
            observations.escaping_var_names().contains("$g"),
            available,
            "{environment}"
        );
        assert_eq!(
            observations
                .flag_at(function.cfg.entry, usize::MAX, "$g")
                .contains(EscapeFlag::GLOBAL),
            available,
            "{environment}"
        );
        assert!(!observations.escaping_var_names().contains("g"));
    }
    let unavailable =
        analyse_var_observability_with_metadata_context(&function.cfg, registry.facts(), None);
    assert!(unavailable.escaping_var_names().is_empty());
    let foreign = tcl_registry::model::ingress::static_context_for("tcl9.0");
    let observations = analyse_var_observability_with_metadata_context(
        &function.cfg,
        registry.facts(),
        Some(foreign.into()),
    );
    assert!(observations.escaping_var_names().is_empty());
}

/// Selects one uniquely labelled method through the public inventory (the
/// in-crate original is the `#[cfg(test)]` `MethodInventory::unique_display`).
trait UniqueMethodDisplay {
    fn unique_display(
        &self,
        label: &str,
    ) -> Option<(
        tcl_compiler::command_binding::ir::ProcedureId,
        &tcl_compiler::command_binding::ir::MethodDef,
    )>;
}

impl UniqueMethodDisplay for tcl_compiler::command_binding::ir::MethodInventory {
    fn unique_display(
        &self,
        label: &str,
    ) -> Option<(
        tcl_compiler::command_binding::ir::ProcedureId,
        &tcl_compiler::command_binding::ir::MethodDef,
    )> {
        let mut matches = self
            .into_iter()
            .filter(|(_, method)| method.reporting_label() == label);
        let (id, method) = matches.next()?;
        matches.next().is_none().then_some((*id, method))
    }
}

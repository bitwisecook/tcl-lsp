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

#[test]
fn reached_iteration_assignments_replace_missing_incoming_provenance() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let dialect = tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6);
    let mut state = ResolveContext::for_function("::p");
    state.invocation_dialect = Some(dialect);
    state.define_literal("unrelated", "KEEP", registry.facts());
    let words = [tcl_registry::InvocationWord::Literal("x y")];
    let arguments = tcl_registry::InvocationArguments::structured(&words).with_dialect(dialect);
    assert_eq!(
        transfer_source_iteration_bindings(&mut state, &[0], arguments, registry.facts(), 77),
        SourceIterationBindingOutcome::Entered
    );
    for name in ["x", "y"] {
        let target = resolve_literal_access(
            name,
            &state,
            false,
            registry.facts(),
            tcl_registry::TraceOperation::Read,
        );
        assert_eq!(
            state.contents_origin(&target),
            tcl_compiler::var_resolve::ContentsOrigin::WrittenAt(77)
        );
        assert_eq!(
            state.contents_presence(&target),
            tcl_compiler::var_resolve::ContentsPresence::Defined
        );
        assert_eq!(state.literal_value(name, registry.facts()), None);
    }
    assert_eq!(
        state.literal_value("unrelated", registry.facts()),
        Some("KEEP")
    );
}

#[test]
fn iteration_kind_error_preserves_prior_stores_and_selected_container_policy() {
    crate::install_surfaces();
    // Actual C 8.4–9.1 writes x before failing on array a. Jim 0.84
    // replaces the dictionary-valued root and enters the body.
    for (profile, dialect, expected) in [
        (
            "tcl8.6",
            tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6),
            SourceIterationBindingOutcome::StoreError,
        ),
        (
            "jim",
            tcl_native_model::InvocationDialect::of_point(
                tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_84),
            ),
            SourceIterationBindingOutcome::Entered,
        ),
    ] {
        let registry = tcl_registry::model::ingress::static_context_for(profile).commands();
        let mut state = ResolveContext::for_function("::p");
        state.invocation_dialect = Some(dialect);
        state.define_literal("a(k)", "OLD", registry.facts());
        let element = resolve_literal_access(
            "a(k)",
            &state,
            false,
            registry.facts(),
            tcl_registry::TraceOperation::Write,
        );
        state.record_contents_write(&element, 1, false);
        let words = [tcl_registry::InvocationWord::Literal("x a")];
        let arguments = tcl_registry::InvocationArguments::structured(&words).with_dialect(dialect);
        assert_eq!(
            transfer_source_iteration_bindings(&mut state, &[0], arguments, registry.facts(), 77),
            expected,
            "{profile}"
        );
        let first = resolve_literal_access(
            "x",
            &state,
            false,
            registry.facts(),
            tcl_registry::TraceOperation::Read,
        );
        assert_eq!(
            state.contents_origin(&first),
            tcl_compiler::var_resolve::ContentsOrigin::WrittenAt(77),
            "{profile}"
        );
    }
}

#[test]
fn native_loop_conditions_retain_source_reads_without_replay_boundaries() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    for loop_script in [
        "while {$x} {incr x -1}",
        "for {set i 0} {$x} {incr x -1} {}",
    ] {
        let source = format!("proc p {{}} {{set x 1; {loop_script}}}");
        let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for(
            &source,
            registry.facts(),
            false,
        );
        let function = unit.function("::p").unwrap();
        let conditions: Vec<_> = function
            .cfg
            .blocks
            .iter()
            .filter_map(|(&block, body)| {
                let Some(tcl_compiler::command_binding::cfg::Terminator::Branch {
                    condition,
                    condition_base,
                    ..
                }) = &body.terminator
                else {
                    return None;
                };
                matches!(condition, tcl_compiler::expr_ast::ExprNode::Var { .. }).then_some((
                    block,
                    condition,
                    *condition_base,
                ))
            })
            .collect();
        assert_eq!(conditions.len(), 1, "{loop_script}");
        for (block, condition, base) in conditions {
            assert!(
                function.cfg.condition_binding_sites.contains_key(&block),
                "{loop_script}"
            );
            assert!(
                !function.cfg.command_boundary_sites.contains_key(&block),
                "{loop_script}"
            );
            let view = tcl_compiler::ssa::SsaSourceView::at_terminator(&function.ssa, block);
            assert!(view.source_tokens().is_some(), "{loop_script}");
            assert!(
                view.read_expression_variable_contents(condition, base, registry.facts())
                    .is_some(),
                "{loop_script}"
            );
        }
    }
}
use tcl_compiler::var_resolve::ResolveContext;
use tcl_compiler::var_resolve::cell_key;
use tcl_compiler::var_resolve::resolve_literal_access;
use tcl_compiler::var_resolve::resolve_literal_place;
use tcl_compiler::var_resolve::resolve_place;
use tcl_compiler::variable_bindings::*;
use tcl_names::place;
use tcl_names::place::PlaceKind;
use tcl_registry::CommandRegistry;

#[test]
fn ordered_output_addresses_decline_only_after_possible_observers() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    let words = [
        tcl_registry::InvocationWord::Literal("error fail"),
        tcl_registry::InvocationWord::Literal("result"),
        tcl_registry::InvocationWord::Literal("options"),
    ];
    let arguments = tcl_registry::InvocationArguments::structured(&words);
    let facts = registry
        .resolve_structured_invocation(
            tcl_registry::InvocationWords::from_arguments(
                tcl_registry::InvocationWord::Literal("catch"),
                arguments,
            ),
            registry.own_surface_query(),
        )
        .resolved()
        .unwrap()
        .facts();
    let mut state = ResolveContext::for_function("::p");
    state.define_literal("result", "OLD", registry.facts());
    state.define_literal("options", "OLD", registry.facts());
    let result = variable_operand_access(
        arguments,
        1,
        &state,
        registry.facts(),
        tcl_registry::TraceOperation::Write,
        false,
    );
    state.traced.insert(cell_key(&result));
    assert_eq!(
        uncertain_variable_output_addresses(
            &facts,
            arguments,
            &state,
            registry.facts(),
            Some(&[1, 2])
        ),
        std::collections::BTreeSet::from([2])
    );
    assert!(
        uncertain_variable_output_addresses(
            &facts,
            arguments,
            &state,
            registry.facts(),
            Some(&[2, 1])
        )
        .is_empty()
    );
    assert_eq!(
        uncertain_variable_output_addresses(&facts, arguments, &state, registry.facts(), None),
        std::collections::BTreeSet::from([2])
    );
    let writes = source_variable_write_places_with_output_order(
        &facts,
        arguments,
        &state,
        registry.facts(),
        Some(&[1, 2]),
    );
    assert!(writes.iter().any(|place| place.kind == PlaceKind::Unknown));
    assert!(!writes.iter().any(|place| place.name == "options"));
    let options = variable_operand_access(
        arguments,
        2,
        &state,
        registry.facts(),
        tcl_registry::TraceOperation::Write,
        false,
    );
    state.traced.insert(cell_key(&options));
    assert_eq!(
        uncertain_variable_output_addresses(&facts, arguments, &state, registry.facts(), None),
        std::collections::BTreeSet::from([1, 2])
    );
}

#[test]
fn bounded_array_store_preserves_unrelated_namespace_and_value_facts() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let words = [
        tcl_registry::InvocationWord::ArrayElementName { root: "a" },
        tcl_registry::InvocationWord::Literal("NEW"),
    ];
    let arguments = tcl_registry::InvocationArguments::structured(&words);
    let facts = registry
        .resolve_structured_invocation(
            tcl_registry::InvocationWords::from_arguments(
                tcl_registry::InvocationWord::Literal("set"),
                arguments,
            ),
            registry.own_surface_query(),
        )
        .resolved()
        .expect("native set")
        .facts();
    let mut state = ResolveContext::for_function("::top");
    state.define_literal("unrelated", "KEPT", registry.facts());
    let writes = source_variable_write_places(&facts, arguments, &state, registry.facts());
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].kind, PlaceKind::ArrayElem);
    assert_eq!(writes[0].name, "a");
    transfer_source_namespace_cells(&mut state, &facts, arguments, registry.facts(), false, 10);
    assert_eq!(
        state.literal_value("unrelated", registry.facts()),
        Some("KEPT")
    );
    assert!(state.namespace_cells.present.contains("::a"));
    assert!(!state.dynamic_bindings);
}

#[test]
fn caller_reference_distinguishes_defined_unknown_contents_from_absence() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("jim").commands();
    let mut parent = ResolveContext::for_function("::parent");
    parent.invocation_dialect = Some(tcl_native_model::InvocationDialect::of_profile(
        tcl_registry::model::ingress::resolve_environment("jim").unit_profile(),
    ));
    parent.define_unknown_contents("parameter", registry.facts());
    let frame = tcl_names::variable::VariableExecutionFrame::Procedure {
        namespace: "::".to_owned(),
        identity: "reference-call".to_owned(),
    };
    let mut child = parent.enter_called_frame(&frame);
    assert_eq!(
        bind_caller_reference(&mut child, "v", Some("parameter"), registry.facts()),
        CallerReferenceBinding::Bound
    );
    assert_eq!(
        tcl_compiler::var_resolve::canonical_literal_variable_name("v", &child, registry.facts()),
        tcl_compiler::var_resolve::canonical_literal_variable_name(
            "parameter",
            &parent,
            registry.facts()
        )
    );
    assert_eq!(child.literal_value("v", registry.facts()), None);
    let mut child = parent.enter_called_frame(&frame);
    assert_eq!(
        bind_caller_reference(&mut child, "v", Some("absent"), registry.facts()),
        CallerReferenceBinding::Missing
    );
    parent.widen();
    let mut child = parent.enter_called_frame(&frame);
    assert_eq!(
        bind_caller_reference(&mut child, "v", Some("absent"), registry.facts()),
        CallerReferenceBinding::Unknown
    );
}
#[test]
fn no_value_list_append_preserves_existing_cells_and_initialises_missing_cells() {
    crate::install_surfaces();
    for environment in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let registry = tcl_registry::model::ingress::static_context_for(environment).commands();
        let dialect = tcl_native_model::InvocationDialect::of_profile(
            tcl_registry::model::ingress::resolve_environment(environment).unit_profile(),
        );
        let mut state = ResolveContext::for_function("::p");
        state.invocation_dialect = Some(dialect);
        state.define_literal("x", "OLD", registry.facts());
        let arguments = tcl_registry::InvocationArguments::literals(&["x"]).with_dialect(dialect);
        let facts = registry
            .resolve_invocation("lappend", &["x"], dialect.authoring_query())
            .expect("native no-value form")
            .facts();
        let before = resolve_literal_place("x", &state, false, registry.facts());
        let origin = state.read_contents_origin(&before, registry.facts());
        assert_eq!(
            source_variable_write_places(&facts, arguments, &state, registry.facts()).len(),
            0
        );
        transfer_source_namespace_cells(&mut state, &facts, arguments, registry.facts(), false, 50);
        assert_eq!(state.literal_value("x", registry.facts()), Some("OLD"));
        assert_eq!(
            state.read_contents_origin(&before, registry.facts()),
            origin
        );
        let missing = tcl_registry::InvocationArguments::literals(&["new"]).with_dialect(dialect);
        let missing_facts = registry
            .resolve_invocation("lappend", &["new"], dialect.authoring_query())
            .expect("native no-value form")
            .facts();
        let target = resolve_literal_place("new", &state, false, registry.facts());
        state.contents_presence.insert(
            tcl_compiler::var_resolve::cell_key(&target),
            tcl_compiler::var_resolve::ContentsPresence::Undefined,
        );
        transfer_source_namespace_cells(
            &mut state,
            &missing_facts,
            missing,
            registry.facts(),
            false,
            60,
        );
        assert_eq!(
            state.literal_value("new", registry.facts()),
            Some(""),
            "{environment}"
        );
    }
}

/// The interpreter creates its startup variables before the document
/// runs, so reading one at file level does not raise and what follows is
/// reached.
///
/// tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1.0 print `1 1 1 1 1 1` for
/// `puts [list [info exists argv] [info exists argv0] [info exists env]
/// [info exists tcl_version] [info exists tcl_platform] [info exists
/// auto_path]]`, and `1` for `catch {set x $never_created}`.
#[test]
fn a_startup_variable_read_at_file_level_reaches_what_follows() {
    crate::install_surfaces();
    let unresolved = |source: &str, release: &str| {
        tcl_compiler::analyser::Analyser::new()
            .analyse(source, release)
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == tcl_core_types::DiagCode::W123)
            .count()
    };
    for release in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        for read in [
            "$argv",
            "$argv0",
            "$env(HOME)",
            "$tcl_version",
            "$tcl_platform(os)",
            "$auto_path",
        ] {
            let source = format!("set seen {read}\nnosuch\n");
            assert_eq!(unresolved(&source, release), 1, "{release}: {read}");
        }
        // A name the interpreter never created still ends the script.
        assert_eq!(
            unresolved("set seen $never_created\nnosuch\n", release),
            0,
            "{release}"
        );
    }
}

/// Run `check` over the public CFG point context before a probe command
/// appended to `script`, in `proc f {} {script}` built under `dialect`:
/// the variable state the analysis carries there.
fn with_probe_state(
    script: &str,
    dialect: &str,
    check: impl FnOnce(&ResolveContext, &CommandRegistry),
) {
    let registry = tcl_registry::model::ingress::static_context_for(dialect).commands();
    let source = format!("proc f {{}} {{{script}\nputs PROBE}}");
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for(
        &source,
        registry.facts(),
        false,
    );
    let function = unit.function("::f").expect("procedure body");
    let points = function.ssa.point_contexts.as_ref().unwrap();
    let (block, index) = function
        .cfg
        .blocks
        .iter()
        .find_map(|(&block, body)| {
            body.statements
                .iter()
                .position(|statement| {
                    statement
                        .tokens()
                        .is_some_and(|tokens| tokens.argv_texts.iter().any(|word| word == "PROBE"))
                })
                .map(|index| (block, index))
        })
        .expect("probe statement");
    check(points.before_statement(block, index), registry);
}

#[test]
fn current_frame_alias_retargets_at_the_binding_operation() {
    crate::install_surfaces();
    let mut first = None;
    with_probe_state("upvar 0 x y", "tcl8.6", |state, registry| {
        let y = resolve_place("y", state, false, registry.facts());
        assert_eq!(y, resolve_place("x", state, false, registry.facts()));
        first = Some(y);
    });
    let first = first.unwrap();
    with_probe_state("upvar 0 x y\nupvar 0 z y", "tcl8.6", |state, registry| {
        let second = resolve_place("y", state, false, registry.facts());
        assert_eq!(second, resolve_place("z", state, false, registry.facts()));
        assert!(!place::overlap(&first, &second));
    });
}

#[test]
fn alias_chain_retargeting_follows_the_runtime_link_policy() {
    crate::install_surfaces();
    for (dialect, expected) in [
        ("tcl8.4", "OLD"),
        ("tcl8.5", "OLD"),
        ("tcl8.6", "OLD"),
        ("tcl9.0", "OLD"),
        ("tcl9.1", "OLD"),
        ("jim", "NEW"),
    ] {
        with_probe_state(
            "set x OLD\nset z NEW\nupvar 0 x a\nupvar 0 a b\nupvar 0 z a",
            dialect,
            |state, registry| {
                assert_eq!(
                    state.literal_value("b", registry.facts()),
                    Some(expected),
                    "{dialect}: {state:#?}"
                );
            },
        );
    }
}

#[test]
fn trace_callbacks_follow_operation_and_exact_element_address() {
    use tcl_registry::TraceOperation::{Read, Unset, Write};
    crate::install_surfaces();
    let first = "trace add variable a(k) write callback";
    with_probe_state(first, "tcl8.6", |state, registry| {
        assert!(resolve_literal_access("a(k)", state, false, registry.facts(), Write).observed);
        assert!(!resolve_literal_access("a(j)", state, false, registry.facts(), Write).observed);
        assert!(!resolve_literal_access("a(k)", state, false, registry.facts(), Read).observed);
        assert!(!resolve_literal_access("a", state, true, registry.facts(), Unset).observed);
        assert!(resolve_literal_access("a", state, true, registry.facts(), Write).observed);
    });
    let second = format!("{first}\ntrace add variable a read callback");
    with_probe_state(&second, "tcl8.6", |state, registry| {
        assert!(resolve_literal_access("a(j)", state, false, registry.facts(), Read).observed);
        assert!(
            !resolve_literal_access("unrelated", state, false, registry.facts(), Write).observed
        );
    });
    let third = format!("{second}\ntrace add variable a(j) unset callback");
    with_probe_state(&third, "tcl8.6", |state, registry| {
        assert!(resolve_literal_access("a", state, false, registry.facts(), Unset).observed);
    });
}

#[test]
fn braced_substitution_preserves_literal_element_and_dollar_name() {
    use tcl_registry::TraceOperation::Read;
    crate::install_surfaces();
    with_probe_state(
        "trace add variable {a($i)} read callback\ntrace add variable {$x} read callback",
        "tcl8.6",
        |state, registry| {
            let literal = tcl_compiler::var_resolve::resolve_substitution_access(
                "${a($i)}",
                state,
                registry.facts(),
                Read,
            );
            assert_eq!(
                literal.index.as_ref().map(|index| index.kind),
                Some(place::IndexKind::Literal)
            );
            assert!(literal.observed);
            assert!(!resolve_literal_access("a(k)", state, false, registry.facts(), Read).observed);
            let dynamic = tcl_compiler::var_resolve::resolve_substitution_access(
                "$a($i)",
                state,
                registry.facts(),
                Read,
            );
            assert_eq!(
                dynamic.index.as_ref().map(|index| index.kind),
                Some(place::IndexKind::Dynamic)
            );
            assert!(dynamic.observed);
            assert!(
                tcl_compiler::var_resolve::resolve_substitution_access(
                    "${$x}",
                    state,
                    registry.facts(),
                    Read
                )
                .observed
            );
        },
    );
}

#[test]
fn scalar_unset_preserves_alias() {
    crate::install_surfaces();
    let scalar = "set x 1\nupvar 0 x y\nunset y";
    with_probe_state(scalar, "tcl8.6", |state, registry| {
        assert_eq!(
            resolve_place("y", state, false, registry.facts()),
            resolve_place("x", state, false, registry.facts())
        );
    });
}

#[test]
fn unset_removes_element_trace_before_recreation() {
    use tcl_registry::TraceOperation::Write;
    crate::install_surfaces();
    let element = "set a(k) 1\ntrace add variable a(k) write callback\nunset a(k)";
    with_probe_state(element, "tcl8.6", |state, registry| {
        assert!(!resolve_literal_access("a(k)", state, false, registry.facts(), Write).observed);
    });
    let root = format!("{element}\nset a(k) 2\ntrace add variable a(k) write callback\nunset a");
    with_probe_state(&root, "tcl8.6", |state, registry| {
        assert!(!resolve_literal_access("a(k)", state, false, registry.facts(), Write).observed);
    });
}

#[test]
fn exact_trace_removal_counts_duplicates_and_tracks_cells_across_alias_retargeting() {
    crate::install_surfaces();
    let added = "upvar 0 x y\n\
                 trace add variable y read callback\n\
                 trace add variable y read callback\n\
                 upvar 0 z y";
    with_probe_state(added, "tcl8.6", |state, registry| {
        assert!(!resolve_place("y", state, false, registry.facts()).observed);
        assert!(resolve_place("x", state, false, registry.facts()).observed);
    });
    let once = format!("{added}\ntrace remove variable x read callback");
    with_probe_state(&once, "tcl8.6", |state, registry| {
        assert!(resolve_place("x", state, false, registry.facts()).observed);
    });
    let twice = format!("{once}\ntrace remove variable x read callback");
    with_probe_state(&twice, "tcl8.6", |state, registry| {
        assert!(!resolve_place("x", state, false, registry.facts()).observed);
    });
}

#[test]
fn namespace_deletion_removes_trace_registrations_from_old_cells() {
    use tcl_registry::TraceOperation::Write;
    crate::install_surfaces();
    with_probe_state(
        "namespace eval ::N {}\n\
         trace add variable ::N::x write callback\n\
         namespace delete ::N\n\
         namespace eval ::N {}",
        "tcl8.6",
        |state, registry| {
            assert!(
                !resolve_literal_access("::N::x", state, false, registry.facts(), Write).observed
            );
        },
    );
}

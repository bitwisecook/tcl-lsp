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

//! Moved from `tcl-compiler/src/command_binding/source_representation.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceAnalysisOptions;
use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_syntax::value::ValueRepresentation;

fn analyse(source: &str) -> SourceCommandBindings {
    analyse_entered(source, false)
}

/// Entered by an embedding host that registers its own native commands:
/// its object types may carry conversion hooks that run anything.
fn analyse_hosted(source: &str) -> SourceCommandBindings {
    analyse_entered(source, true)
}

fn analyse_entered(source: &str, host_extensible_command_table: bool) -> SourceCommandBindings {
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        tcl_registry::model::ingress::static_context_for("tcl8.6")
            .commands()
            .facts(),
        SourceAnalysisOptions {
            host_extensible_command_table,
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                ..Default::default()
            },
            ..Default::default()
        },
    )
}

#[test]
fn normal_procedure_results_preserve_only_current_representation_receipts() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    for (source, expected) in [
        (
            "proc make {raw} {list k $raw}; proc f {raw} {set x [make $raw]; set view $x}",
            ValueRepresentation::List,
        ),
        (
            "proc make {raw} {if {$raw} {return [list k v]}; list k $raw}; proc f {raw} {set x [make $raw]; set view $x}",
            ValueRepresentation::Unknown,
        ),
        (
            "proc observer {command code result op} {dict size $result}; proc make {raw} {list k $raw}; trace add execution make leave observer; proc f {raw} {set x [make $raw]; set view $x}",
            ValueRepresentation::Unknown,
        ),
    ] {
        let bindings = analyse(source);
        let offset = u32::try_from(source.rfind("$x").unwrap()).unwrap();
        let reads = bindings.variable_accesses_in_span(tcl_lexer::Span::new(offset, offset + 2));
        assert_eq!(reads.len(), 1, "{source}");
        for context in reads[0].context_alternatives() {
            let place = tcl_compiler::var_resolve::resolve_substitution_access(
                &reads[0].original_spelling,
                context,
                registry.facts(),
                tcl_registry::TraceOperation::Read,
            );
            assert_eq!(
                context.contents_representation_at(&place),
                expected,
                "{source}"
            );
        }
    }
}

#[test]
fn unknown_outer_iteration_objects_keep_a_callback_residual() {
    crate::install_surfaces();
    // All six engine probes retain updater/free effects even on zero-trip
    // inputs: tcl-syntax/tests/data/native_list_methods/string-callbacks/README.md.
    let source = "proc f {items} {foreach x $items {set d [dict create k $x]; llength $d}}";
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let bindings = analyse_hosted(source);
    let point = bindings.invocation_at_source(
        "llength",
        u32::try_from(source.rfind("llength").unwrap()).unwrap(),
    );
    let target = tcl_compiler::var_resolve::resolve_literal_access(
        "d",
        &point.variable_context,
        false,
        registry.facts(),
        tcl_registry::TraceOperation::Read,
    );
    assert_eq!(
        point.variable_context.contents_representation_at(&target),
        ValueRepresentation::Unknown
    );
    assert!(
        !point
            .variable_context
            .read_produces_value(&target, registry.facts())
    );
}

#[test]
fn an_entered_loop_constructor_retains_unknown_bytes_with_its_actual_representation() {
    crate::install_surfaces();
    // Unknown outer objects can invoke updater/free hooks before iteration:
    // tcl-syntax/tests/data/native_list_methods/string-callbacks/README.md.
    // Keep the element bytes unknown, with an actual ordinary outer List.
    let source = "proc f {item} {set items [list $item]; foreach x $items {set d [dict create k $x]; llength $d}}";
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let bindings = analyse(source);
    let point = bindings.invocation_at_source(
        "llength",
        u32::try_from(source.rfind("llength").unwrap()).unwrap(),
    );
    let target = tcl_compiler::var_resolve::resolve_literal_access(
        "d",
        &point.variable_context,
        false,
        registry.facts(),
        tcl_registry::TraceOperation::Read,
    );
    assert!(
        point
            .variable_context
            .literal_contents_at(&target, registry.facts())
            .is_none()
    );
    assert_eq!(
        point.variable_context.contents_representation_at(&target),
        ValueRepresentation::Dict,
        "target={target:?} presence={:?} origin={:?} kind={:?} representations={:?}",
        point.variable_context.contents_presence(&target),
        point.variable_context.contents_origin(&target),
        point.variable_context.root_contents_kind(&target),
        point.variable_context.value_representations,
    );
}

#[test]
fn callback_container_conversion_reaches_the_retained_caller_alias() {
    crate::install_surfaces();
    let source = "proc observe args {upvar 1 dictionary destination; llength $destination}; proc f {} {set dictionary [dict create k 1]; upvar 0 dictionary view; trace add variable view write observe; set dictionary [dict create k 2]; llength $view}";
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let bindings = analyse(source);
    let point = bindings.invocation_at_source(
        "llength",
        u32::try_from(source.rfind("llength").unwrap()).unwrap(),
    );
    let target = tcl_compiler::var_resolve::resolve_literal_access(
        "view",
        &point.variable_context,
        false,
        registry.facts(),
        tcl_registry::TraceOperation::Read,
    );
    let callback_offset = u32::try_from(source.find("$destination").unwrap()).unwrap();
    let callback_reads = bindings
        .variable_accesses_in_span(tcl_lexer::Span::new(callback_offset, callback_offset + 12));
    let callback_proofs = callback_reads
        .iter()
        .flat_map(|read| {
            read.context_alternatives().iter().map(|context| {
                let place = tcl_compiler::var_resolve::resolve_substitution_access(
                    &read.original_spelling,
                    context,
                    registry.facts(),
                    tcl_registry::TraceOperation::Read,
                );
                (
                    place.clone(),
                    context.read_produces_value(&place, registry.facts()),
                    context
                        .literal_contents_at(&place, registry.facts())
                        .map(str::to_owned),
                    context.contents_representation_at(&place),
                )
            })
        })
        .collect::<Vec<_>>();
    assert_eq!(
        point.variable_context.contents_representation_at(&target),
        ValueRepresentation::List,
        "target={target:?} presence={:?} origin={:?} kind={:?} representations={:?} callback={callback_proofs:?}",
        point.variable_context.contents_presence(&target),
        point.variable_context.contents_origin(&target),
        point.variable_context.root_contents_kind(&target),
        point.variable_context.value_representations
    );
}

#[test]
fn ordinary_list_length_completion_does_not_rejoin_a_pending_return_world() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    for (definition, expected) in [
        ("proc convert {} {llength $::d}", ValueRepresentation::List),
        (
            "rename llength saved; proc llength value {return -code return 0}; proc convert {} {llength $::d}",
            ValueRepresentation::Dict,
        ),
    ] {
        let source = format!("set d [dict create k 1]; {definition}; convert; puts $d");
        let bindings = analyse(&source);
        let point = bindings.invocation_at_source(
            "puts",
            u32::try_from(source.rfind("puts").unwrap()).unwrap(),
        );
        let receiver = tcl_compiler::var_resolve::resolve_literal_access(
            "d",
            &point.variable_context,
            false,
            registry.facts(),
            tcl_registry::TraceOperation::Read,
        );
        assert_eq!(
            point.variable_context.contents_representation_at(&receiver),
            expected,
            "definition {definition:?}"
        );
    }
}

#[test]
fn list_range_shape_requires_a_current_ordinary_nonempty_selection() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    for (input, first, last, expected) in [
        ("[$constructor 7]", "0", "1", ValueRepresentation::List),
        ("[$constructor 7]", "2", "3", ValueRepresentation::Unknown),
        ("$unknown", "0", "1", ValueRepresentation::Unknown),
    ] {
        let source = format!(
            "proc f {{unknown}} {{set constructor list; set x [lrange {input} {first} {last}]; puts $x}}"
        );
        let bindings = analyse(&source);
        let point = bindings.invocation_at_source(
            "puts",
            u32::try_from(source.rfind("puts").unwrap()).unwrap(),
        );
        let place = tcl_compiler::var_resolve::resolve_literal_access(
            "x",
            &point.variable_context,
            false,
            registry.facts(),
            tcl_registry::TraceOperation::Read,
        );
        assert_eq!(
            point.variable_context.contents_representation_at(&place),
            expected,
            "{source}"
        );
    }
}

#[test]
fn unknown_constructor_bytes_retain_the_actual_result_representation() {
    crate::install_surfaces();
    for constructor in ["dict create k $value", "list $value"] {
        let source = format!("proc f {{value}} {{set d [{constructor}]; llength $d}}");
        let bindings = analyse(&source);
        let point = bindings.invocation_at_source(
            "llength",
            u32::try_from(source.rfind("llength").unwrap()).unwrap(),
        );
        let target = tcl_compiler::var_resolve::resolve_literal_access(
            "d",
            &point.variable_context,
            false,
            tcl_registry::model::ingress::static_context_for("tcl8.6")
                .commands()
                .facts(),
            tcl_registry::TraceOperation::Read,
        );
        let expected = if constructor.starts_with("dict") {
            ValueRepresentation::Dict
        } else {
            ValueRepresentation::List
        };
        assert!(
            point
                .variable_context
                .literal_contents_at(
                    &target,
                    tcl_registry::model::ingress::static_context_for("tcl8.6")
                        .commands()
                        .facts()
                )
                .is_none()
        );
        assert_eq!(
            point.variable_context.contents_representation_at(&target),
            expected,
            "{constructor}"
        );
    }
}

#[test]
fn compiled_list_representation_requires_the_original_construction_recipe() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    for (constructor, expected) in [
        ("list $value b", ValueRepresentation::List),
        ("list a b", ValueRepresentation::Unknown),
    ] {
        let source = format!("proc f {{value}} {{set d [{constructor}]; llength $d}}");
        let bindings = analyse(&source);
        let point = bindings.invocation_at_source(
            "llength",
            u32::try_from(source.rfind("llength").unwrap()).unwrap(),
        );
        let target = tcl_compiler::var_resolve::resolve_literal_access(
            "d",
            &point.variable_context,
            false,
            registry.facts(),
            tcl_registry::TraceOperation::Read,
        );
        assert_eq!(
            point.variable_context.contents_representation_at(&target),
            expected,
            "{constructor}: the native procedure owns its compiled body"
        );
    }
}

#[test]
fn a_command_leave_coercion_cannot_publish_a_stale_rhs_representation() {
    crate::install_surfaces();
    let source = "set g [dict create k 1]; proc coerce {command code value op} {llength $::g}; trace add execution set leave coerce; set d [set ::g]; trace remove execution set leave coerce; llength $d";
    let bindings = analyse(source);
    let point = bindings.invocation_at_source(
        "llength",
        u32::try_from(source.rfind("llength").unwrap()).unwrap(),
    );
    let target = tcl_compiler::var_resolve::resolve_literal_access(
        "d",
        &point.variable_context,
        false,
        tcl_registry::model::ingress::static_context_for("tcl8.6")
            .commands()
            .facts(),
        tcl_registry::TraceOperation::Read,
    );
    assert_eq!(
        point.variable_context.contents_representation_at(&target),
        ValueRepresentation::Unknown
    );
}

#[test]
fn a_frozen_constructor_representation_survives_only_unchanged_store_callbacks() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    for (callback, expected, contents) in [
        ("", ValueRepresentation::Dict, "k 2"),
        (
            "upvar 1 d destination; llength $destination",
            ValueRepresentation::List,
            "k 2",
        ),
        (
            "upvar 1 d destination; set destination changed",
            ValueRepresentation::Unknown,
            "changed",
        ),
    ] {
        let source = format!(
            "proc observe args {{{callback}}}; set d [dict create k 1]; trace add variable d write observe; set d [dict create k 2]; llength $d"
        );
        let bindings = SourceCommandBindings::analyse_with_options(
            &source,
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
        let point = bindings.invocation_at_source(
            "llength",
            u32::try_from(source.rfind("llength $d").unwrap()).unwrap(),
        );
        let target = tcl_compiler::var_resolve::resolve_literal_access(
            "d",
            &point.variable_context,
            false,
            registry.facts(),
            tcl_registry::TraceOperation::Read,
        );
        assert_eq!(
            point.variable_context.contents_representation_at(&target),
            expected,
            "callback {callback:?}",
        );
        assert_eq!(
            point
                .variable_context
                .literal_contents_at(&target, registry.facts()),
            Some(contents),
            "callback {callback:?}",
        );
    }
}

#[test]
fn a_range_after_literal_indices_retains_its_actual_normal_list_result() {
    crate::install_surfaces();
    let source = "proc f {lst} {set constructor list; set lst [$constructor 7]; set x [lrange $lst 0 1]; expr {$x} + 1}";
    for dialect in ["tcl8.6", "tcl9.1"] {
        let registry = tcl_registry::model::ingress::static_context_for(dialect).commands();
        let profile = registry.profile().unwrap();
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
        let point = bindings.invocation_at_source(
            "expr",
            u32::try_from(source.rfind("expr").unwrap()).unwrap(),
        );
        let _target = tcl_compiler::var_resolve::resolve_literal_access(
            "x",
            &point.variable_context,
            false,
            registry.facts(),
            tcl_registry::TraceOperation::Read,
        );
    }
}

#[test]
fn scalar_math_results_preserve_only_authenticated_numeric_categories() {
    crate::install_surfaces();
    for profile in ["tcl8.6", "tcl9.1"] {
        let environment = tcl_registry::model::ingress::static_context_for(profile);
        let registry = environment.commands();
        for (source, expected) in [
            (
                "proc f {raw} {set raw [llength [list $raw]]; set d [expr {sqrt($raw)}]; set view $d}",
                Some(tcl_registry::TclType::Double),
            ),
            (
                "proc f {raw} {set d [expr {sqrt($raw)}]; set view $d}",
                None,
            ),
            (
                "proc f {} {set d [expr {sqrt(9)}]; set view $d}",
                Some(tcl_registry::TclType::Double),
            ),
            (
                "proc ::tcl::mathfunc::sqrt raw {return CHANGED}; proc f {raw} {set d [expr {sqrt($raw)}]; set view $d}",
                None,
            ),
            (
                "proc change {name key op} {upvar 1 $name receiver; set receiver CHANGED}; proc f {raw} {trace add variable d write change; set d [expr {sqrt(9)}]; set view $d}",
                None,
            ),
        ] {
            let bindings = SourceCommandBindings::analyse_with_options(
                source,
                tcl_lexer::LexerConfig::for_profile(registry.profile()),
                registry.facts(),
                SourceAnalysisOptions {
                    invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(
                        registry.profile().unwrap(),
                    )),
                    native_compilation:
                        tcl_compiler::environment_ingress::authoring_native_compilation(),
                    ..SourceAnalysisOptions::default()
                },
            );
            let offset = u32::try_from(source.rfind("$d").unwrap()).unwrap();
            let reads =
                bindings.variable_accesses_in_span(tcl_lexer::Span::new(offset, offset + 2));
            assert_eq!(reads.len(), 1, "{profile}: {source}");
            for context in reads[0].context_alternatives() {
                let place = tcl_compiler::var_resolve::resolve_literal_place(
                    reads[0].original_spelling.trim_start_matches('$'),
                    context,
                    false,
                    registry.facts(),
                );
                assert_eq!(
                    context.contents_native_numeric_category_at(&place, registry.facts()),
                    expected,
                    "{profile}: {source}"
                );
            }
        }
    }
}

#[test]
fn jim_math_weakens_only_the_actual_integer_operand_category() {
    crate::install_surfaces();
    let environment = tcl_registry::model::ingress::static_context_for("jim");
    let registry = environment.commands();
    let source = "proc f {raw} {incr raw; set d [expr {sqrt($raw)}]; set integer_view $raw; set double_view $d}";
    let entry: crate::unit_support::native_entry::CapturedNativeEntry =
        crate::unit_support::native_entry::captured_native_entry(registry.profile().unwrap());
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::for_profile(registry.profile()),
        registry.facts(),
        SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(
                registry.profile().unwrap(),
            )),
            native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
            native_entry: Some(&entry),
            ..SourceAnalysisOptions::default()
        },
    );
    for (spelling, category) in [
        ("$raw", tcl_registry::TclType::Numeric),
        ("$d", tcl_registry::TclType::Double),
    ] {
        let offset = u32::try_from(source.rfind(spelling).unwrap()).unwrap();
        let reads = bindings.variable_accesses_in_span(tcl_lexer::Span::new(
            offset,
            offset + u32::try_from(spelling.len()).unwrap(),
        ));
        assert_eq!(reads.len(), 1);
        for context in reads[0].context_alternatives() {
            let place = tcl_compiler::var_resolve::resolve_literal_place(
                reads[0].original_spelling.trim_start_matches('$'),
                context,
                false,
                registry.facts(),
            );
            assert_eq!(
                context.contents_native_numeric_category_at(&place, registry.facts()),
                Some(category),
                "{spelling}"
            );
            assert!(
                context
                    .contents_native_numeric_at(&place, registry.facts())
                    .is_none()
            );
        }
    }
}

#[test]
fn jim_math_without_a_retained_table_cannot_publish_a_category() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("jim").commands();
    let source = "proc f {raw} {incr raw; set d [expr {sqrt($raw)}]; set view $d}";
    let mut entry: crate::unit_support::native_entry::CapturedNativeEntry =
        crate::unit_support::native_entry::captured_native_entry(registry.profile().unwrap());
    entry.math_functions = None;
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::for_profile(registry.profile()),
        registry.facts(),
        SourceAnalysisOptions {
            native_entry: Some(&entry),
            invocation_dialect: registry
                .profile()
                .map(tcl_native_model::InvocationDialect::of_profile),
            native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
            ..SourceAnalysisOptions::default()
        },
    );
    let offset = u32::try_from(source.rfind("$d").unwrap()).unwrap();
    let reads = bindings.variable_accesses_in_span(tcl_lexer::Span::new(offset, offset + 2));
    assert_eq!(reads.len(), 1);
    for context in reads[0].context_alternatives() {
        let place = tcl_compiler::var_resolve::resolve_literal_place(
            reads[0].original_spelling.trim_start_matches('$'),
            context,
            false,
            registry.facts(),
        );
        assert_eq!(
            context.contents_native_numeric_category_at(&place, registry.facts()),
            None
        );
    }
}

#[test]
fn range_bytes_are_independent_of_its_normal_list_shape() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    for (arguments, first, last, expected) in [
        ("a b c", "0", "end", Some("a b c")),
        ("a b c", "1", "end", Some("b c")),
        ("a b c", "-10", "100", Some("a b c")),
        ("{a b} c", "1", "end", Some("c")),
        ("{a b} c", "0", "0", Some("{a b}")),
        ("#value c", "0", "0", Some("{#value}")),
    ] {
        let source = format!(
            "proc f {{}} {{set constructor list; set lst [$constructor {arguments}]; set x [lrange $lst {first} {last}]; set view $x}}"
        );
        let bindings = analyse(&source);
        let offset = u32::try_from(source.rfind("$x").unwrap()).unwrap();
        let reads = bindings.variable_accesses_in_span(tcl_lexer::Span::new(offset, offset + 2));
        assert_eq!(reads.len(), 1, "{source}");
        for context in reads[0].context_alternatives() {
            let place = tcl_compiler::var_resolve::resolve_literal_place(
                reads[0].original_spelling.trim_start_matches('$'),
                context,
                false,
                registry.facts(),
            );
            assert_eq!(
                context.contents_representation_at(&place),
                ValueRepresentation::List,
                "{source}"
            );
            assert_eq!(
                context.literal_contents_at(&place, registry.facts()),
                expected,
                "{source}"
            );
        }
    }
}

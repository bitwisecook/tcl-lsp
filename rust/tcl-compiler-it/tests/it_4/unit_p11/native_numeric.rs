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
use tcl_compiler::command_binding::SourceAnalysisOptions;
use tcl_compiler::command_binding::SourceCommandBindings;

fn inspect_read<T>(
    source: &str,
    profile: &str,
    inspect: impl FnOnce(
        &tcl_compiler::command_binding::SourceVariableAccess,
        &tcl_registry::CommandRegistry,
    ) -> T,
) -> T {
    let context = tcl_registry::model::ingress::static_context_for(profile);
    let registry = context.commands();
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::for_profile(registry.profile()),
        registry.facts(),
        SourceAnalysisOptions {
            invocation_dialect: registry
                .profile()
                .map(tcl_native_model::InvocationDialect::of_profile),
            native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                mode: tcl_registry::native_compilation::NativeCompilationMode::BytecodeObject,
                frame: tcl_registry::native_compilation::NativeCompilationFrame::ScriptCode,
                ..Default::default()
            },
            ..Default::default()
        },
    );
    let offset = u32::try_from(source.rfind("$x").unwrap()).unwrap();
    let reads = bindings.variable_accesses_in_span(tcl_lexer::Span::new(offset, offset + 2));
    assert_eq!(reads.len(), 1, "retained original x read: {profile}");
    inspect(&reads[0], registry)
}

#[test]
fn a_coercing_write_callback_retires_an_arithmetic_result_shape() {
    crate::install_surfaces();
    let source = "proc observe args {upvar 1 x slot; llength $slot}; proc f {raw} {trace add variable x write observe; set x [expr {$raw+0}]; expr {$x+1}}";
    inspect_read(source, "tcl8.6", |read, registry| {
        for context in read.context_alternatives() {
            let place = tcl_compiler::var_resolve::resolve_substitution_access(
                &read.original_spelling,
                context,
                registry.facts(),
                tcl_registry::TraceOperation::Read,
            );
            assert!(!context.contents_already_native_numeric_at(&place, registry.facts()));
        }
    });
}

#[test]
fn a_count_result_shape_retires_after_a_coercing_write_callback() {
    crate::install_surfaces();
    let source = "proc observe args {upvar 1 x slot; llength $slot}; proc f {items} {trace add variable x write observe; set x [llength $items]; expr {$x+1}}";
    inspect_read(source, "tcl8.6", |read, registry| {
        for context in read.context_alternatives() {
            let place = tcl_compiler::var_resolve::resolve_substitution_access(
                &read.original_spelling,
                context,
                registry.facts(),
                tcl_registry::TraceOperation::Read,
            );
            assert!(!context.contents_already_native_numeric_at(&place, registry.facts()));
        }
    });
}

#[test]
fn an_expression_script_cannot_preserve_an_increment_shape() {
    crate::install_surfaces();
    inspect_read(
        "proc f {x} {incr x; expr {[llength $x]+1}; expr {$x+1}}",
        "tcl8.6",
        |read, registry| {
            for context in read.context_alternatives() {
                let place = tcl_compiler::var_resolve::resolve_substitution_access(
                    &read.original_spelling,
                    context,
                    registry.facts(),
                    tcl_registry::TraceOperation::Read,
                );
                assert!(!context.contents_already_native_numeric_at(&place, registry.facts()));
            }
        },
    );
}

#[test]
fn joined_numeric_producers_retain_only_their_closed_current_category() {
    use tcl_registry::TclType;
    crate::install_surfaces();
    for (left, right, expected) in [
        ("[llength {a b}]", "[expr {$raw<<1}]", Some(TclType::Int)),
        (
            "[expr {sqrt(4)}]",
            "[expr {sqrt(9)}]",
            Some(TclType::Double),
        ),
        (
            "[llength {a b}]",
            "[expr {sqrt(9)}]",
            Some(TclType::Numeric),
        ),
        ("[llength {a b}]", "2", None),
        ("[llength {a b}]", "[opaque]", None),
    ] {
        let source = format!(
            "proc f {{condition raw}} {{if {{$condition}} {{set x {left}}} else {{set x {right}}}; set view $x}}"
        );
        inspect_read(&source, "tcl8.6", |read, registry| {
            assert_ne!(read.context_alternatives(), []);
            for context in read.context_alternatives() {
                let place = tcl_compiler::var_resolve::resolve_substitution_access(
                    &read.original_spelling,
                    context,
                    registry.facts(),
                    tcl_registry::TraceOperation::Read,
                );
                assert_eq!(
                    context.contents_native_numeric_category_at(&place, registry.facts()),
                    expected,
                    "{source}: {:?}",
                    context.value_representations
                );
                assert!(
                    context
                        .contents_native_numeric_at(&place, registry.facts())
                        .is_none()
                );
                assert_eq!(
                    context.contents_native_string_access_closed_at(&place, registry.facts()),
                    right != "[opaque]" && right != "2",
                    "{source}"
                );
            }
        });
    }
}

#[test]
fn executed_arithmetic_result_shape_is_independent_of_operand_erasure() {
    crate::install_surfaces();
    for profile in ["tcl8.6", "tcl9.1"] {
        for (expression, expected) in [
            ("$raw+0", true),
            ("$raw<<1", true),
            ("~$raw", true),
            ("$raw==7", false),
            ("$raw||1", false),
            ("!$raw", false),
            ("2+2", false),
            ("$raw", false),
        ] {
            let source = format!("proc f {{raw}} {{set x [expr {{{expression}}}]; expr {{$x+1}}}}");
            inspect_read(&source, profile, |read, registry| {
                for context in read.context_alternatives() {
                    let place = tcl_compiler::var_resolve::resolve_substitution_access(
                        &read.original_spelling,
                        context,
                        registry.facts(),
                        tcl_registry::TraceOperation::Read,
                    );
                    assert_eq!(
                        context.contents_already_native_numeric_at(&place, registry.facts()),
                        expected,
                        "{profile}: {expression}: {:?}",
                        context.value_representations
                    );
                    assert!(
                        context
                            .contents_native_numeric_at(&place, registry.facts())
                            .is_none()
                    );
                }
            });
        }
    }
}

#[test]
fn pooled_native_result_contents_do_not_mint_a_numeric_representation() {
    crate::install_surfaces();
    for profile in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        for (expression, expected) in [("2+2", "4"), ("false", "false")] {
            let source = format!("set x [expr {{{expression}}}]; expr {{$x+1}}");
            inspect_read(&source, profile, |read, registry| {
                let [context] = read.context_alternatives() else {
                    panic!("one retained physical read");
                };
                let place = tcl_compiler::var_resolve::resolve_substitution_access(
                    &read.original_spelling,
                    context,
                    registry.facts(),
                    tcl_registry::TraceOperation::Read,
                );
                assert_eq!(
                    context.literal_contents_at(&place, registry.facts()),
                    Some(expected),
                    "{profile}: native normal result bytes remain independent of pool representation"
                );
            });
        }
    }
}

#[test]
fn normalised_result_strings_prove_only_literal_pool_disjointness() {
    crate::install_surfaces();
    for profile in ["tcl8.6", "tcl9.0", "jim"] {
        for (expression, expected) in [("$raw+0", true), ("+$raw", false), ("$raw**1", false)] {
            let source = format!(
                "proc f {{raw}} {{set x [expr {{{expression}}}]; expr {{$x == \"hello\"}}}}"
            );
            inspect_read(&source, profile, |read, registry| {
                for context in read.context_alternatives() {
                    let place = tcl_compiler::var_resolve::resolve_substitution_access(
                        &read.original_spelling,
                        context,
                        registry.facts(),
                        tcl_registry::TraceOperation::Read,
                    );
                    assert_eq!(
                        context.contents_already_native_numeric_at(&place, registry.facts()),
                        expected,
                        "{profile}: {expression}: {:?}",
                        context.value_representations
                    );
                    assert!(
                        context
                            .literal_contents_at(&place, registry.facts())
                            .is_none()
                    );
                    if expected {
                        let mut unknown = context.as_ref().clone();
                        unknown.invalidate_shared_representations();
                        assert!(
                            !unknown.contents_already_native_numeric_at(&place, registry.facts())
                        );
                    }
                }
            });
        }
    }
}

#[test]
fn integer_contents_join_closes_conversion_without_an_intrep_or_value() {
    crate::install_surfaces();
    let source = "proc f {flag x} {if {$flag} {set x 0; llength $x} else {incr x}; puts $x}";
    inspect_read(source, "tcl8.6", |read, registry| {
        assert_ne!(read.context_alternatives(), []);
        for context in read.context_alternatives() {
            let place = tcl_compiler::var_resolve::resolve_substitution_access(
                &read.original_spelling,
                context,
                registry.facts(),
                tcl_registry::TraceOperation::Read,
            );
            assert!(!context.contents_already_native_numeric_at(&place, registry.facts()));
            assert!(
                context
                    .literal_contents_at(&place, registry.facts())
                    .is_none()
            );
        }
    });
}

#[test]
fn stock_length_cache_requires_the_selected_original_class() {
    crate::install_surfaces();
    // Same-object probes include Tcl 9 numeric Length preservation:
    // tcl-syntax/tests/data/native_list_methods/stock_length/README.md.
    for (profile, expected) in [
        ("tcl8.4", tcl_syntax::value::ValueRepresentation::List),
        ("tcl8.5", tcl_syntax::value::ValueRepresentation::List),
        ("tcl8.6", tcl_syntax::value::ValueRepresentation::List),
        ("tcl9.0", tcl_syntax::value::ValueRepresentation::Unknown),
        ("tcl9.1", tcl_syntax::value::ValueRepresentation::Unknown),
    ] {
        inspect_read("set x 0; llength $x; puts $x", profile, |read, registry| {
            assert_ne!(read.context_alternatives(), []);
            for context in read.context_alternatives() {
                let place = tcl_compiler::var_resolve::resolve_substitution_access(
                    &read.original_spelling,
                    context,
                    registry.facts(),
                    tcl_registry::TraceOperation::Read,
                );
                assert_eq!(
                    context.contents_representation_at(&place),
                    expected,
                    "{profile}: {:?}",
                    context.value_representations
                );
                assert!(!context.contents_already_native_numeric_at(&place, registry.facts()));
            }
        });
    }
}

#[test]
fn normal_length_preserves_only_the_audited_numeric_cache() {
    crate::install_surfaces();
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        inspect_read(
            "proc f {x} {set ordinary [list $x]; set x [llength $ordinary]; incr x; llength $x; puts $x}",
            profile,
            |read, registry| {
                assert_ne!(read.context_alternatives(), []);
                let preserves = matches!(profile, "tcl9.0" | "tcl9.1");
                for context in read.context_alternatives() {
                    let place = tcl_compiler::var_resolve::resolve_substitution_access(
                        &read.original_spelling,
                        context,
                        registry.facts(),
                        tcl_registry::TraceOperation::Read,
                    );
                    assert_eq!(
                        context.contents_already_native_numeric_at(&place, registry.facts()),
                        preserves,
                        "{profile}: {:?}",
                        context.value_representations
                    );
                    assert_eq!(
                        context.contents_representation_at(&place),
                        if preserves {
                            tcl_syntax::value::ValueRepresentation::Unknown
                        } else {
                            tcl_syntax::value::ValueRepresentation::List
                        },
                        "{profile}"
                    );
                    // Cache preservation retires concrete operand/epoch receipts.
                }
            },
        );
    }
}

#[test]
fn fresh_stock_integer_contents_survive_without_current_integer_cache() {
    crate::install_surfaces();
    for profile in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        inspect_read(
            "set x 0; expr {$x < 3}; puts $x",
            profile,
            |read, registry| {
                assert_ne!(read.context_alternatives(), []);
                for context in read.context_alternatives() {
                    let place = tcl_compiler::var_resolve::resolve_substitution_access(
                        &read.original_spelling,
                        context,
                        registry.facts(),
                        tcl_registry::TraceOperation::Read,
                    );
                    assert_ne!(
                        context.contents_native_numeric_category_at(&place, registry.facts()),
                        Some(tcl_registry::TclType::Int)
                    );
                }
            },
        );
    }
}

#[test]
fn unknown_increment_contents_prove_only_current_numeric_shape() {
    crate::install_surfaces();
    inspect_read(
        "proc f {x} {set ordinary [list $x]; set x [llength $ordinary]; incr x; expr {$x+1}}",
        "tcl8.6",
        |read, registry| {
            let [context] = read.context_alternatives() else {
                panic!("one retained physical formal read");
            };
            let place = tcl_compiler::var_resolve::resolve_substitution_access(
                &read.original_spelling,
                context,
                registry.facts(),
                tcl_registry::TraceOperation::Read,
            );
            assert!(
                context.contents_already_native_numeric_at(&place, registry.facts()),
                "place={place:?} success={} presence={:?} origin={:?} kind={:?} dialect={:?} repr={:?}",
                context.read_produces_value(&place, registry.facts()),
                context.contents_presence(&place),
                context.contents_origin(&place),
                context.root_contents_kind(&place),
                context.invocation_dialect,
                context.value_representations
            );
            assert!(
                context
                    .contents_native_numeric_at(&place, registry.facts())
                    .is_none()
            );
            assert_eq!(
                context.contents_representation_at(&place),
                tcl_syntax::value::ValueRepresentation::Unknown
            );
            let mut coerced = context.as_ref().clone();
            coerced.invalidate_shared_representations();
            assert!(!coerced.contents_already_native_numeric_at(&place, registry.facts()));
        },
    );
}

#[test]
fn unknown_list_length_result_proves_shape_without_numeric_contents() {
    crate::install_surfaces();
    for profile in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        inspect_read(
            "proc f {items} {set ordinary [dict create k $items]; set count [llength $ordinary]; set x $count; expr {$x+1}}",
            profile,
            |read, registry| {
                for context in read.context_alternatives() {
                    let place = tcl_compiler::var_resolve::resolve_substitution_access(
                        &read.original_spelling,
                        context,
                        registry.facts(),
                        tcl_registry::TraceOperation::Read,
                    );
                    assert!(
                        context.contents_already_native_numeric_at(&place, registry.facts()),
                        "{profile}: {place:?} {:?}",
                        context.value_representations
                    );
                    assert!(
                        context
                            .literal_contents_at(&place, registry.facts())
                            .is_none()
                    );
                    assert!(
                        context
                            .contents_native_numeric_at(&place, registry.facts())
                            .is_none()
                    );
                    assert_eq!(
                        context.contents_representation_at(&place),
                        tcl_syntax::value::ValueRepresentation::Unknown
                    );
                }
            },
        );
    }
}

#[test]
fn native_count_shape_follows_only_actual_value_formals() {
    crate::install_surfaces();
    for (actual, expected) in [("[llength {a b}]", true), ("2", false)] {
        for source in [
            format!("proc p {{x}} {{expr {{$x+1}}}}; p {actual}"),
            format!("apply {{{{x}} {{expr {{$x+1}}}}}} {actual}"),
        ] {
            inspect_read(&source, "tcl8.6", |read, registry| {
                for context in read.context_alternatives() {
                    let place = tcl_compiler::var_resolve::resolve_substitution_access(
                        &read.original_spelling,
                        context,
                        registry.facts(),
                        tcl_registry::TraceOperation::Read,
                    );
                    assert_eq!(
                        context.contents_already_native_numeric_at(&place, registry.facts()),
                        expected,
                        "{actual}: {:?}",
                        context.value_representations
                    );
                }
            });
        }
    }
}

#[test]
fn a_write_callback_can_coerce_an_increment_shape_without_changing_bytes() {
    crate::install_surfaces();
    let source = "proc observe args {upvar 1 x slot; llength $slot}; proc f {x} {trace add variable x write observe; incr x; expr {$x+1}}";
    inspect_read(source, "tcl8.6", |read, registry| {
        for context in read.context_alternatives() {
            let place = tcl_compiler::var_resolve::resolve_substitution_access(
                &read.original_spelling,
                context,
                registry.facts(),
                tcl_registry::TraceOperation::Read,
            );
            assert!(!context.contents_already_native_numeric_at(&place, registry.facts()));
        }
    });
}

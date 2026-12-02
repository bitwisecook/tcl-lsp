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

//! Teardown and destructive-path targets, possible and available options, file arguments and diagnostic options.

use super::*;

#[test]
fn original_destructive_source_paths_keep_dynamic_and_captured_option_boundaries() {
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    use tcl_registry::InvocationWord::{Dynamic, Literal};
    crate::install_surfaces();
    let owner =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    for (arguments, expected, unknown) in [
        (
            vec![Literal("delete"), Dynamic, Literal("later")],
            1..2,
            true,
        ),
        (
            vec![
                Literal("delete"),
                Literal("-force"),
                Literal("--"),
                Dynamic,
                Literal("later"),
            ],
            3..5,
            false,
        ),
        (vec![Literal("mkdir"), Dynamic, Dynamic], 1..3, false),
    ] {
        let selected =
            tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
                owner.commands().facts(),
                Some(owner.context()),
                tcl_registry::InvocationWords::structured(Literal("file"), &arguments),
                tcl_dialect::model::InvocationRealm::RuleLoader,
            )
            .resolved()
            .unwrap();
        let paths = selected
            .authored_source_destructive_path_arguments()
            .unwrap();
        assert_eq!(paths.arguments, expected);
        assert_eq!(paths.selection_unknown, unknown);
        assert_eq!(paths.subcommands.len(), 1);
        assert!(matches!(arguments[0], Literal(name) if paths.subcommands[0] == name));
    }
}

#[test]
fn original_destructive_source_paths_refuse_unknown_widths_and_unselected_descriptors() {
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    use tcl_registry::InvocationWord::{Dynamic, Expanded, Literal, Opaque};
    crate::install_surfaces();
    let owner =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    for arguments in [
        vec![Literal("delete"), Literal("-unknown"), Dynamic],
        vec![Literal("delete"), Expanded, Dynamic],
        vec![Literal("delete"), Opaque, Dynamic],
        vec![Dynamic, Literal("--"), Dynamic],
        vec![Literal("exists"), Dynamic],
    ] {
        let resolution =
            tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
                owner.commands().facts(),
                Some(owner.context()),
                tcl_registry::InvocationWords::structured(Literal("file"), &arguments),
                tcl_dialect::model::InvocationRealm::RuleLoader,
            );
        assert!(
            resolution
                .resolved()
                .and_then(|selected| selected.authored_source_destructive_path_arguments())
                .is_none(),
            "{arguments:?}"
        );
    }
}

#[test]
fn source_possible_options_branch_over_admitted_widths_and_terminators() {
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Pure selected descriptor/source layout, without handler execution.
    static OPTIONS: &[tcl_registry::hover::OptionSpec] = &[
        tcl_registry::hover::OptionSpec {
            name: "--",
            surface: Some(SpecSurface::TCL86_PLUS),
            ..tcl_registry::hover::OptionSpec::DEFAULT
        },
        tcl_registry::hover::OptionSpec {
            name: "-flag",
            ..tcl_registry::hover::OptionSpec::DEFAULT
        },
        tcl_registry::hover::OptionSpec {
            name: "-value",
            value: tcl_registry::hover::OptionValue::value("value"),
            ..tcl_registry::hover::OptionSpec::DEFAULT
        },
    ];
    crate::install_surfaces();
    let mut registry = CommandRegistry::build_default();
    registry.insert(tcl_registry::CommandSpec {
        name: "source-options",
        options: OPTIONS,
        ..tcl_registry::CommandSpec::DEFAULT
    });
    let dynamic = tcl_registry::InvocationWord::Dynamic;
    let literal = tcl_registry::InvocationWord::Literal;
    for (arguments, expected) in [
        (vec![dynamic, literal("data"), dynamic], vec![0, 2]),
        (vec![literal("-v"), dynamic, dynamic], vec![0, 2]),
        (vec![literal("--"), dynamic], vec![]),
        (vec![literal("data"), dynamic], vec![]),
        (vec![literal("-missing"), dynamic], vec![0]),
    ] {
        let words =
            tcl_registry::InvocationWords::structured(literal("source-options"), &arguments);
        let selected = registry
            .resolve_structured_invocation(words, Some(SurfaceQuery::core(Family::Tcl, "8.6")))
            .resolved()
            .unwrap();
        assert_eq!(
            selected
                .authored_source_possible_option_arguments()
                .unwrap()
                .arguments,
            expected
        );
        let older = registry
            .resolve_structured_invocation(words, Some(SurfaceQuery::core(Family::Tcl, "8.4")))
            .resolved()
            .unwrap();
        assert!(older.authored_source_possible_option_arguments().is_none());
    }
    let expanded = [tcl_registry::InvocationWord::Expanded];
    let selected = registry
        .resolve_structured_invocation(
            tcl_registry::InvocationWords::structured(literal("source-options"), &expanded),
            Some(SurfaceQuery::core(Family::Tcl, "8.6")),
        )
        .resolved()
        .unwrap();
    assert!(
        selected
            .authored_source_possible_option_arguments()
            .is_none()
    );
}

#[test]
// naming.core.original-registry-context-completion
// docs/design/analysis/name-resolution-proofs/original-registry-context-completion.md
fn source_completion_options_keep_selected_form_and_surface() {
    use tcl_registry::InvocationWord::Literal;
    static BASE: &[tcl_registry::hover::OptionSpec] = &[tcl_registry::hover::OptionSpec {
        name: "-base",
        ..tcl_registry::hover::OptionSpec::DEFAULT
    }];
    static FIRST: &[tcl_registry::hover::OptionSpec] = &[
        tcl_registry::hover::OptionSpec {
            name: "-first",
            ..tcl_registry::hover::OptionSpec::DEFAULT
        },
        tcl_registry::hover::OptionSpec {
            name: "-new",
            surface: Some(SpecSurface::TCL90_PLUS),
            ..tcl_registry::hover::OptionSpec::DEFAULT
        },
    ];
    static SECOND: &[tcl_registry::hover::OptionSpec] = &[tcl_registry::hover::OptionSpec {
        name: "-second",
        ..tcl_registry::hover::OptionSpec::DEFAULT
    }];
    static FORMS: &[tcl_registry::forms::CommandForm] = &[
        tcl_registry::forms::CommandForm {
            name: "first",
            arity: tcl_registry::Arity::exact(3),
            literal_argument_prefix: Some(tcl_registry::forms::LiteralArgumentPrefix::exact(&[
                "first",
            ])),
            options: FIRST,
            ..tcl_registry::forms::CommandForm::DEFAULT
        },
        tcl_registry::forms::CommandForm {
            name: "second",
            arity: tcl_registry::Arity::exact(3),
            literal_argument_prefix: Some(tcl_registry::forms::LiteralArgumentPrefix::exact(&[
                "second",
            ])),
            options: SECOND,
            ..tcl_registry::forms::CommandForm::DEFAULT
        },
    ];
    let mut registry = CommandRegistry::build_default();
    registry.insert(tcl_registry::CommandSpec {
        name: "source-completion-forms",
        options: BASE,
        command_forms: FORMS,
        ..tcl_registry::CommandSpec::DEFAULT
    });
    for (selector, version, expected) in [
        ("first", "8.6", vec!["-base", "-first"]),
        ("second", "8.6", vec!["-base", "-second"]),
        ("first", "9.0", vec!["-base", "-first", "-new"]),
    ] {
        let arguments = [Literal(selector), Literal("-value"), Literal("")];
        let selected = registry
            .resolve_structured_invocation(
                tcl_registry::InvocationWords::structured(
                    Literal("source-completion-forms"),
                    &arguments,
                ),
                Some(SurfaceQuery::core(Family::Tcl, version)),
            )
            .resolved()
            .unwrap();
        assert_eq!(
            selected
                .authored_source_available_options()
                .unwrap()
                .into_iter()
                .map(|option| option.name)
                .collect::<Vec<_>>(),
            expected,
        );
    }
    for selector in [Literal("missing"), tcl_registry::InvocationWord::Dynamic] {
        let arguments = [selector, Literal("-value"), Literal("")];
        let selected = registry
            .resolve_structured_invocation(
                tcl_registry::InvocationWords::structured(Literal("string"), &arguments),
                Some(SurfaceQuery::core(Family::Tcl, "8.6")),
            )
            .resolved()
            .unwrap();
        assert!(selected.authored_source_available_options().is_none());
    }
}

#[test]
// naming.core.original-registry-context-completion
// docs/design/analysis/name-resolution-proofs/original-registry-context-completion.md
fn source_completion_options_require_actual_nested_selector() {
    use tcl_registry::InvocationWord::{Dynamic, Literal};
    let registry = CommandRegistry::build_default();
    for operation in [Literal("configure"), Literal("create")] {
        let arguments = [
            Literal("ensemble"),
            operation,
            Literal("-prefixes"),
            Literal(""),
        ];
        let selected = registry
            .resolve_structured_invocation(
                tcl_registry::InvocationWords::structured(Literal("namespace"), &arguments),
                Some(SurfaceQuery::core(Family::Tcl, "8.6")),
            )
            .resolved()
            .unwrap();
        assert!(
            selected
                .authored_source_available_options()
                .unwrap()
                .iter()
                .any(|option| option.name == "-prefixes")
        );
    }
    for arguments in [
        vec![
            Literal("ensemble"),
            Dynamic,
            Literal("-prefixes"),
            Literal(""),
        ],
        vec![
            Literal("ensemble"),
            Literal("missing"),
            Literal("-prefixes"),
            Literal(""),
        ],
        vec![Literal("ensemble")],
    ] {
        let selected = registry
            .resolve_structured_invocation(
                tcl_registry::InvocationWords::structured(Literal("namespace"), &arguments),
                Some(SurfaceQuery::core(Family::Tcl, "8.6")),
            )
            .resolved()
            .unwrap();
        assert!(selected.authored_source_available_options().is_none());
        assert!(selected.authored_source_diagnostic_options().is_none());
    }
}

#[test]
fn original_source_file_argument_keeps_available_forms_and_unknown_selectors() {
    // naming.diagnostic.registry-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
    // Selected source form only; no native file or accepted handler follows.
    use tcl_registry::InvocationWord::{Dynamic, Expanded, Literal};
    crate::install_surfaces();
    let current =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let older = tcl_registry::model::ingress::static_context_for("tcl8.4")
        .with_command_store(std::sync::Arc::clone(current.commands()));
    let newer = tcl_registry::model::ingress::static_context_for("tcl9.0")
        .with_command_store(std::sync::Arc::clone(current.commands()));
    for (arguments, expected_current, expected_older, expected_newer) in [
        (vec![Dynamic], Some(0), Some(0), Some(0)),
        (
            vec![Literal("-encoding"), Dynamic, Dynamic],
            Some(2),
            None,
            Some(2),
        ),
        (vec![Literal("-nopkg"), Dynamic], None, None, Some(1)),
        (vec![Literal("-enc"), Dynamic, Dynamic], None, None, None),
        (vec![Dynamic, Dynamic, Dynamic], None, None, None),
        (vec![Expanded], None, None, None),
    ] {
        for (context, expected) in [
            (current.as_ref(), expected_current),
            (&older, expected_older),
            (&newer, expected_newer),
        ] {
            // No original Native dialect is donated from this context.
            let selected =
                tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
                    context.commands().facts(),
                    Some(context.context()),
                    tcl_registry::InvocationWords::structured(Literal("source"), &arguments),
                    tcl_dialect::model::InvocationRealm::RuleLoader,
                )
                .resolved()
                .unwrap();
            assert_eq!(
                selected.authored_source_file_argument(),
                expected,
                "{arguments:?}"
            );
        }
    }
    let arguments = [Literal("literal")];
    let selected =
        tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
            current.commands().facts(),
            Some(current.context()),
            tcl_registry::InvocationWords::structured(Literal("puts"), &arguments),
            tcl_dialect::model::InvocationRealm::RuleLoader,
        )
        .resolved()
        .unwrap();
    assert!(selected.authored_source_file_argument().is_none());
}

#[test]
fn original_invokehidden_options_keep_the_path_prefix_and_actual_availability() {
    // naming.diagnostic.registry-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
    // Native source anchor: native_event_original/source/8.6.18/tclInterp.c
    // OPT_INVOKEHID scans i=3 while the path remains original objv[2].
    use tcl_registry::InvocationWord::{Dynamic, Literal};
    crate::install_surfaces();
    let current =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let older = tcl_registry::model::ingress::static_context_for("tcl8.4")
        .with_command_store(std::sync::Arc::clone(current.commands()));
    let dialect = tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6);
    let arguments = [
        Literal("invokehidden"),
        Dynamic,
        Literal("-namespace"),
        Dynamic,
        Dynamic,
    ];
    for (context, available) in [(current.as_ref(), true), (&older, false)] {
        let selected =
            tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
                context.commands().facts(),
                Some(context.context()),
                tcl_registry::InvocationWords::structured(Literal("interp"), &arguments)
                    .with_dialect(dialect),
                tcl_dialect::model::InvocationRealm::RuleLoader,
            )
            .resolved()
            .unwrap();
        let scan = selected.authored_source_diagnostic_options().unwrap();
        assert_eq!(selected.semantics.options.positional_prefix_words, 1);
        let [option] = scan.options.as_slice() else {
            panic!("selected original option")
        };
        assert_eq!(option.argument, 2);
        assert_eq!(option.values, Some(3..4));
        assert_eq!(option.available, available);
        assert_eq!(scan.boundary, AuthoredSourceOptionBoundary::Dynamic(4));
    }
}

#[test]
fn source_diagnostic_options_keep_nested_prefixes_and_unknown_boundaries() {
    crate::install_surfaces();
    // naming.diagnostic.registry-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
    let registry = tcl_registry::CommandRegistry::build_default();
    let dialect = tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6);
    for (words, expected) in [
        (vec!["ensemble", "create", "-command", "::E"], 2),
        (vec!["ensemble", "configure", "-map", "-prefixes", "0"], 3),
    ] {
        let args = words
            .iter()
            .map(|word| tcl_registry::InvocationWord::Literal(word))
            .collect::<Vec<_>>();
        let invocation = registry
            .resolve_structured_invocation(
                tcl_registry::InvocationWords::structured(
                    tcl_registry::InvocationWord::Literal("namespace"),
                    &args,
                )
                .with_dialect(dialect),
                Some(tcl_dialect::model::SurfaceQuery::core(
                    tcl_dialect::model::Family::Tcl,
                    "8.6",
                )),
            )
            .resolved()
            .unwrap();
        let scan = invocation.authored_source_diagnostic_options().unwrap();
        assert_eq!(scan.options.len(), 1, "{words:?}: {scan:?}");
        assert_eq!(scan.options[0].argument, expected);
    }
    let args = [
        tcl_registry::InvocationWord::Literal("-nocase"),
        tcl_registry::InvocationWord::Dynamic,
        tcl_registry::InvocationWord::Literal("-all"),
    ];
    let invocation = registry
        .resolve_structured_invocation(
            tcl_registry::InvocationWords::structured(
                tcl_registry::InvocationWord::Literal("regexp"),
                &args,
            )
            .with_dialect(dialect),
            Some(tcl_dialect::model::SurfaceQuery::core(
                tcl_dialect::model::Family::Tcl,
                "8.6",
            )),
        )
        .resolved()
        .unwrap();
    let scan = invocation.authored_source_diagnostic_options().unwrap();
    assert_eq!(scan.options.len(), 1);
    assert_eq!(
        scan.boundary,
        tcl_registry::resolved_invocation::AuthoredSourceOptionBoundary::Dynamic(1)
    );
}

/// A word whose literal prefix is not `-` can never be an option, so the
/// option run ends there: tclsh 8.6.18 and 9.0.4 read `regexp "prefix$pat" $s`
/// (pat x, s y) as the pattern and answer 0.
#[test]
fn a_dynamic_word_with_a_literal_prefix_ends_the_option_run_as_a_positional() {
    crate::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    let dialect = tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6);
    let args = [
        tcl_registry::InvocationWord::Literal("-nocase"),
        tcl_registry::InvocationWord::DynamicNonOption,
        tcl_registry::InvocationWord::Dynamic,
    ];
    let invocation = registry
        .resolve_structured_invocation(
            tcl_registry::InvocationWords::structured(
                tcl_registry::InvocationWord::Literal("regexp"),
                &args,
            )
            .with_dialect(dialect),
            Some(tcl_dialect::model::SurfaceQuery::core(
                tcl_dialect::model::Family::Tcl,
                "8.6",
            )),
        )
        .resolved()
        .unwrap();
    let scan = invocation.authored_source_diagnostic_options().unwrap();
    assert_eq!(scan.options.len(), 1);
    assert_eq!(
        scan.boundary,
        tcl_registry::resolved_invocation::AuthoredSourceOptionBoundary::Positional(1)
    );
}

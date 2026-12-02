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

//! Resolving calls and invocations: form selection, subcommand outcomes, semantic operations and option terminators.

use super::*;

#[test]
fn form_selection_counts_available_options_on_the_declared_axis() {
    static OPTIONS: [crate::hover::OptionSpec; 2] = [
        crate::hover::OptionSpec {
            name: "-later",
            surface: Some(SpecSurface::TCL91),
            ..crate::hover::OptionSpec::DEFAULT
        },
        crate::hover::OptionSpec {
            name: "-package",
            lifecycle: crate::lifecycle::Lifecycle::introduced_in("2.0"),
            ..crate::hover::OptionSpec::DEFAULT
        },
    ];
    static FORMS: [crate::forms::CommandForm; 1] = [crate::forms::CommandForm {
        name: "positional",
        arity: crate::Arity::exact(1).with_positionals(),
        options: &OPTIONS,
        ..crate::forms::CommandForm::DEFAULT
    }];
    let mut registry = CommandRegistry::build_default();
    registry.insert(crate::CommandSpec {
        name: "counted",
        required_package: Some("Counted"),
        command_forms: &FORMS,
        ..crate::CommandSpec::DEFAULT
    });
    for (release, args, selected) in [
        ("9.0", &["-later", "x"][..], false),
        ("9.1", &["-later", "x"][..], true),
        ("9.1", &["-package", "x"][..], true),
    ] {
        let resolved = registry
            .resolve_invocation(
                "counted",
                args,
                Some(SurfaceQuery::core(Family::Tcl, release)),
            )
            .unwrap();
        assert_eq!(resolved.form.is_some(), selected, "{release} {args:?}");
    }
    registry.insert_ambient_package("Counted", "1.0");
    assert!(
        registry
            .resolve_invocation(
                "counted",
                &["-package", "x"],
                Some(SurfaceQuery::core(Family::Tcl, "9.1"))
            )
            .unwrap()
            .form
            .is_none()
    );
    registry.insert_ambient_package("Counted", "2.0");
    let resolved = registry
        .resolve_invocation(
            "counted",
            &["-package", "x"],
            Some(SurfaceQuery::core(Family::Tcl, "9.1")),
        )
        .unwrap();
    assert_eq!(resolved.argument_count_for_arity(), Some(1));
    assert_eq!(resolved.form.map(|form| form.name), Some("positional"));
}

#[test]
fn default_form_integer_uses_the_retained_invocation_grammar() {
    static SUB: [crate::SubCommand; 1] = [crate::SubCommand {
        name: "replace",
        ..crate::SubCommand::DEFAULT
    }];
    static FORMS: [crate::forms::CommandForm; 1] = [crate::forms::CommandForm {
        name: "getter",
        arity: crate::Arity::exact(1),
        ..crate::forms::CommandForm::DEFAULT
    }];
    let mut registry = CommandRegistry::build_default();
    registry.insert(crate::CommandSpec {
        name: "payload_fixture",
        default_form_first_word: Some(crate::spec::DefaultFormFirstWord::Integer),
        subcommands: &SUB,
        command_forms: &FORMS,
        ..crate::CommandSpec::DEFAULT
    });
    for (release, spelling, selected) in [
        ("8.4", "100", true),
        ("9.1", "0d100", true),
        ("8.4", "0d100", false),
    ] {
        let args = [spelling];
        let invocation = registry
            .resolve_invocation(
                "payload_fixture",
                &args,
                Some(SurfaceQuery::core(Family::Tcl, release)),
            )
            .unwrap();
        assert_eq!(
            invocation.form.map(|form| form.name),
            selected.then_some("getter")
        );
    }
    let args = [crate::InvocationWord::Dynamic];
    let unresolved = registry
        .resolve_structured_invocation(
            crate::InvocationWords::structured(
                crate::InvocationWord::Literal("payload_fixture"),
                &args,
            ),
            Some(SurfaceQuery::core(Family::Tcl, "9.1")),
        )
        .resolved()
        .unwrap();
    assert!(unresolved.form.is_none());
    assert!(matches!(
        unresolved.subcommand,
        crate::SubcommandResolution::Indeterminate { .. }
    ));
}

#[test]
fn resolve_call_unknown_command_returns_none() {
    let reg = CommandRegistry::build_default();
    assert!(reg.resolve_call("no_such_cmd", &[], None).is_none());
}

#[test]
fn structured_resolution_reports_computed_and_unknown_command_heads() {
    let reg = CommandRegistry::build_default();
    let no_arguments: [crate::InvocationWord<'_>; 0] = [];

    let computed = reg.resolve_structured_invocation(
        InvocationWords::structured(crate::InvocationWord::Dynamic, &no_arguments),
        None,
    );
    assert_eq!(
        computed.unresolved(),
        Some(crate::InvocationResolutionUnresolved::ComputedHead {
            word_kind: crate::InvocationWordKind::Dynamic,
        })
    );

    let no_literal_arguments: [&str; 0] = [];
    let unknown = reg.resolve_structured_invocation(
        InvocationWords::literals("not-a-registry-command", &no_literal_arguments),
        None,
    );
    assert_eq!(
        unknown.unresolved(),
        Some(crate::InvocationResolutionUnresolved::UnknownLiteralHead {
            spelling: "not-a-registry-command",
        })
    );
}

#[test]
fn literal_form_selectors_choose_the_longest_static_match() {
    const FORMS: &[CommandForm] = &[
        CommandForm {
            name: "tag-one",
            arity: Arity::exact(1),
            literal_argument_prefix: Some(LiteralArgumentPrefix::unique(&["tag"])),
            ..CommandForm::DEFAULT
        },
        CommandForm {
            name: "tag-fallback",
            arity: Arity::exact(3),
            literal_argument_prefix: Some(LiteralArgumentPrefix::unique(&["tag"])),
            ..CommandForm::DEFAULT
        },
        CommandForm {
            name: "tag-bind",
            arity: Arity::exact(3),
            literal_argument_prefix: Some(LiteralArgumentPrefix::unique(&["tag", "bind"])),
            ..CommandForm::DEFAULT
        },
    ];
    const SPEC: CommandSpec = CommandSpec {
        name: "literal-form-fixture",
        arity: Arity::any(),
        command_forms: FORMS,
        ..CommandSpec::DEFAULT
    };

    let mut registry = CommandRegistry::build_default();
    registry.insert(SPEC);
    let form = |args: &[&str]| {
        registry
            .resolve_invocation("literal-form-fixture", args, None)
            .and_then(|resolved| resolved.form)
            .map(|form| form.name)
    };

    assert_eq!(form(&["tag"]), Some("tag-one"), "arity disambiguates");
    assert_eq!(
        form(&["tag", "bind", "script"]),
        Some("tag-bind"),
        "the longer selector overrides its completed prefix"
    );
    assert_eq!(
        form(&["ta", "bi", "script"]),
        Some("tag-bind"),
        "each selector word still accepts a unique abbreviation"
    );
    assert_eq!(
        form(&["tag", "other", "value"]),
        Some("tag-fallback"),
        "a static non-match proves that the shorter selector applies"
    );

    let dynamic = [
        InvocationWord::Literal("tag"),
        InvocationWord::Dynamic,
        InvocationWord::Literal("script"),
    ];
    let resolved = registry
        .resolve_structured_invocation(
            InvocationWords::structured(InvocationWord::Literal("literal-form-fixture"), &dynamic),
            None,
        )
        .resolved()
        .expect("fixture command resolves");
    assert!(
        resolved.form.is_none(),
        "a dynamic word that could extend a completed selector must abstain"
    );
}

#[test]
fn unresolved_subcommands_never_fall_back_to_a_top_level_form() {
    const TOP_LEVEL_FORM: CommandForm = CommandForm {
        name: "top-level-form",
        arity: Arity::exact(1),
        ..CommandForm::DEFAULT
    };
    const SUBCOMMANDS: &[SubCommand] = &[
        SubCommand {
            name: "alpha",
            ..SubCommand::DEFAULT
        },
        SubCommand {
            name: "alpine",
            ..SubCommand::DEFAULT
        },
    ];
    const SPEC: CommandSpec = CommandSpec {
        name: "subcommand-form-fixture",
        arity: Arity::any(),
        subcommands: SUBCOMMANDS,
        command_forms: &[TOP_LEVEL_FORM],
        ..CommandSpec::DEFAULT
    };

    let mut reg = CommandRegistry::build_default();
    reg.insert(SPEC);
    let dynamic_arguments = [crate::InvocationWord::Dynamic];
    let dynamic = reg
        .resolve_structured_invocation(
            InvocationWords::structured(
                crate::InvocationWord::Literal("subcommand-form-fixture"),
                &dynamic_arguments,
            ),
            None,
        )
        .resolved()
        .expect("fixture command resolves");
    assert!(matches!(
        dynamic.subcommand,
        SubcommandResolution::Indeterminate { .. }
    ));
    assert!(dynamic.form.is_none());
    assert!(matches!(
        dynamic.facts().subcommand,
        crate::OwnedSubcommandResolution::Indeterminate {
            word_kind: crate::InvocationWordKind::Dynamic
        }
    ));

    let ambiguous = reg
        .resolve_invocation("subcommand-form-fixture", &["al"], None)
        .expect("fixture command resolves");
    assert!(matches!(
        ambiguous.subcommand,
        SubcommandResolution::Ambiguous { .. }
    ));
    assert!(ambiguous.form.is_none());
    assert!(matches!(
        ambiguous.facts().subcommand,
        crate::OwnedSubcommandResolution::Ambiguous { ref spelling } if spelling == "al"
    ));

    let unknown = reg
        .resolve_invocation("subcommand-form-fixture", &["missing"], None)
        .expect("fixture command resolves");
    assert!(matches!(
        unknown.subcommand,
        SubcommandResolution::Unknown { .. }
    ));
    assert!(unknown.form.is_none());
    assert!(matches!(
        unknown.facts().subcommand,
        crate::OwnedSubcommandResolution::Unknown { ref spelling } if spelling == "missing"
    ));
}

#[test]
fn semantic_operation_resolution_prefers_form_then_subcommand_then_command() {
    const FORM: CommandForm = CommandForm {
        name: "form",
        arity: Arity::exact(1),
        semantic_operation: Some(crate::SemanticOperationId::StructuredLowering(
            LoweringHookId::Set,
        )),
        ..CommandForm::DEFAULT
    };
    const SUB: SubCommand = SubCommand {
        name: "sub",
        arity: Arity::at_least(0),
        subcommand_forms: &[FORM],
        semantic_operation: Some(crate::SemanticOperationId::StructuredLowering(
            LoweringHookId::Incr,
        )),
        ..SubCommand::DEFAULT
    };
    const SPEC: CommandSpec = CommandSpec {
        name: "semantic-operation-precedence",
        arity: Arity::at_least(0),
        subcommands: &[SUB],
        semantic_operation: Some(crate::SemanticOperationId::StructuredLowering(
            LoweringHookId::Return,
        )),
        ..CommandSpec::DEFAULT
    };

    let mut reg = CommandRegistry::build_default();
    reg.insert(SPEC);

    let command = reg
        .resolve_invocation("semantic-operation-precedence", &[], None)
        .expect("command form resolves");
    assert_eq!(
        command.semantics.operation,
        crate::SemanticOperationId::StructuredLowering(LoweringHookId::Return)
    );

    let sub = reg
        .resolve_invocation("semantic-operation-precedence", &["sub"], None)
        .expect("subcommand form resolves");
    assert_eq!(
        sub.semantics.operation,
        crate::SemanticOperationId::StructuredLowering(LoweringHookId::Incr)
    );

    let form = reg
        .resolve_invocation("semantic-operation-precedence", &["sub", "argument"], None)
        .expect("subcommand form resolves");
    assert_eq!(
        form.semantics.operation,
        crate::SemanticOperationId::StructuredLowering(LoweringHookId::Set)
    );
}

#[test]
fn resolve_call_dialect_filter_blocks_tcl84_dict() {
    let reg = CommandRegistry::build_default();
    // dict is tcl8.5+; resolving against tcl8.4 must fail.
    assert!(
        reg.resolve_call(
            "dict",
            &["create"],
            Some(SurfaceQuery::core(Family::Tcl, "8.4"))
        )
        .is_none()
    );
}

// -- ``resolve_option_terminator`` (W304 driver)
//
// Exercises option-terminator resolution for each command.
// Each W304 fixture
// is rooted in one of these resolver outcomes; the resolver tests
// here pin the per-command shape, the analyser tests pin the
// tristate-severity / two-diagnostic / code-fix behaviour.

#[test]
fn resolve_option_terminator_returns_none_for_unknown_command() {
    let reg = CommandRegistry::build_default();
    assert!(
        reg.resolve_option_terminator("unknownthing", &[], None)
            .is_none()
    );
}

#[test]
fn resolve_option_terminator_returns_none_for_command_without_terminator() {
    let reg = CommandRegistry::build_default();
    // ``set`` does not declare a ``--`` terminator option.
    assert!(
        reg.resolve_option_terminator("set", &["x", "1"], None)
            .is_none()
    );
}

#[test]
fn resolve_option_terminator_subcommand_without_terminator_returns_none() {
    let reg = CommandRegistry::build_default();
    // ``file mtime`` has no ``--`` terminator.
    let profile = reg.resolve_option_terminator("file", &["mtime", "$p"], None);
    assert!(profile.is_none(), "got {profile:?}");
}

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

//! Executable values, retained callbacks, control arms, option variable scope and frame scripts in the authored source.

use super::*;

#[test]
fn source_executable_value_capability_keeps_actual_private_instance_and_nested_options() {
    use super::super::SourceExecutableValueCapability::MayContain;
    const OPTIONS: &[OptionSpec] = &[OptionSpec {
        name: "-script",
        value: crate::hover::OptionValue::script(),
        ..OptionSpec::DEFAULT
    }];
    let mut registry = crate::CommandRegistry::from_surfaces(&[]);
    registry.insert(crate::CommandSpec {
        name: "probe",
        ..crate::CommandSpec::DEFAULT
    });
    let selected = registry
        .resolve_invocation("probe", &["data"], None)
        .unwrap();
    let member = crate::SubCommand {
        name: "run",
        arg_roles: &[(0, crate::ArgRole::Body)],
        ..crate::SubCommand::DEFAULT
    };
    let mut instance = selected;
    instance.selected.instance = true;
    instance.selected.sub = Some(&member);
    assert_eq!(
        instance.authored_source_executable_value_capability(),
        MayContain
    );
    let nested = crate::SubCommand {
        name: "nested",
        sub_subcommands: &[crate::spec::SubSubCommand {
            name: "register",
            options: Some(OPTIONS),
            ..crate::spec::SubSubCommand::DEFAULT
        }],
        ..crate::SubCommand::DEFAULT
    };
    instance.selected.sub = Some(&nested);
    assert_eq!(
        instance.authored_source_executable_value_capability(),
        MayContain
    );
    let form = crate::forms::CommandForm {
        arg_roles: &[(0, crate::ArgRole::LambdaLiteral)],
        ..crate::forms::CommandForm::DEFAULT
    };
    instance.selected.sub = None;
    instance.selected.form = Some(&form);
    assert_eq!(
        instance.authored_source_executable_value_capability(),
        MayContain
    );
    let timing = crate::SubCommand {
        name: "timing",
        script_timing_resolver: Some(|_| Vec::new()),
        ..crate::SubCommand::DEFAULT
    };
    instance.selected.form = None;
    instance.selected.sub = Some(&timing);
    assert_eq!(
        instance.authored_source_executable_value_capability(),
        MayContain
    );
    let callback = crate::SubCommand {
        name: "callback",
        callback_taint_inputs: &[(0, &[])],
        ..crate::SubCommand::DEFAULT
    };
    instance.selected.sub = Some(&callback);
    assert_eq!(
        instance.authored_source_executable_value_capability(),
        MayContain
    );
}

const PROC_SOURCE_ROLES: &[(u8, ArgRole)] = &[
    (0, ArgRole::Name),
    (1, ArgRole::ParamList),
    (2, ArgRole::Body),
];

const PROC_CONFLICTING_SOURCE_ROLES: &[(u8, ArgRole)] = &[
    (0, ArgRole::Name),
    (1, ArgRole::Body),
    (2, ArgRole::ParamList),
];

type ProcSourceCase = (
    Option<crate::hooks::AnalyserHookId>,
    Option<crate::command_table::CommandTableEffect>,
    &'static [(u8, ArgRole)],
    bool,
);

fn authored_proc_source_cases() -> [ProcSourceCase; 4] {
    [
        (
            Some(crate::hooks::AnalyserHookId::Proc),
            Some(crate::command_table::CommandTableEffect::DefinesProcedure),
            PROC_SOURCE_ROLES,
            true,
        ),
        (
            None,
            Some(crate::command_table::CommandTableEffect::DefinesProcedure),
            PROC_SOURCE_ROLES,
            false,
        ),
        (
            Some(crate::hooks::AnalyserHookId::Proc),
            None,
            PROC_SOURCE_ROLES,
            false,
        ),
        (
            Some(crate::hooks::AnalyserHookId::Proc),
            Some(crate::command_table::CommandTableEffect::DefinesProcedure),
            PROC_CONFLICTING_SOURCE_ROLES,
            false,
        ),
    ]
}

#[test]
fn authored_proc_hook_declaration_requires_exact_source_roles_and_transition() {
    for (hook, transition, roles, expected) in authored_proc_source_cases() {
        let mut registry = crate::CommandRegistry::from_surfaces(&[]);
        registry.insert(CommandSpec {
            name: "source-definer",
            arity: Arity::exact(3),
            arg_roles: roles,
            analyser_hook: hook,
            command_table_effect: transition,
            ..CommandSpec::DEFAULT
        });
        let selected = registry
            .resolve_invocation("source-definer", &["provided", "one", ""], None)
            .unwrap();
        assert_eq!(
            selected.authored_source_procedure_arguments().is_some(),
            expected
        );
        if expected {
            assert_eq!(
                selected.authored_source_script_timing_at(2),
                Some(crate::ScriptTiming::Deferred)
            );
            assert_eq!(
                selected.semantics.script_metadata.timing_at(&selected, 2),
                Some(crate::ScriptTiming::SameInvocation)
            );
        }
        assert!(selected.semantics.procedure_definition.is_none());
        assert!(selected.facts().procedure_definition.is_none());
        assert!(
            selected
                .facts_after_success()
                .procedure_definition
                .is_none()
        );
        assert!(selected.semantics.native_compilation.is_none());
        let wrong_arity = registry
            .resolve_invocation("source-definer", &["provided", "one"], None)
            .unwrap();
        assert!(wrong_arity.authored_source_procedure_arguments().is_none());
        let arguments = [crate::InvocationWord::Expanded];
        let expanded = registry
            .resolve_structured_invocation(
                crate::InvocationWords::structured(
                    crate::InvocationWord::Literal("source-definer"),
                    &arguments,
                ),
                None,
            )
            .resolved()
            .unwrap();
        assert!(expanded.authored_source_procedure_arguments().is_none());
    }
    let registry = {
        fn immediate(_: crate::InvocationArguments<'_>) -> Vec<(u8, crate::ScriptTiming)> {
            vec![(2, crate::ScriptTiming::SameInvocation)]
        }
        let mut registry = crate::CommandRegistry::from_surfaces(&[]);
        registry.insert(CommandSpec {
            name: "conflicting-source-definer",
            arity: Arity::exact(3),
            arg_roles: PROC_SOURCE_ROLES,
            analyser_hook: Some(crate::hooks::AnalyserHookId::Proc),
            command_table_effect: Some(crate::command_table::CommandTableEffect::DefinesProcedure),
            script_timing_resolver: Some(immediate),
            ..CommandSpec::DEFAULT
        });
        registry
    };
    let selected = registry
        .resolve_invocation("conflicting-source-definer", &["provided", "one", ""], None)
        .unwrap();
    assert!(selected.authored_source_procedure_arguments().is_none());
    assert_eq!(
        selected.authored_source_script_timing_at(2),
        Some(crate::ScriptTiming::SameInvocation)
    );
}

#[test]
fn a_named_procedure_body_is_not_a_retained_callback() {
    let mut registry = crate::CommandRegistry::from_surfaces(&[]);
    // Jim's `proc` row: a definer without `BODY_RUNS_IN_OWN_FRAME`, because
    // `&name` statics link the defining scope's variables.
    registry.insert(crate::CommandSpec {
        name: "definer",
        traits: Traits::DEFINES_PROCEDURE | Traits::DEFERS_BODY,
        arg_roles: &[(0, crate::ArgRole::Name), (2, crate::ArgRole::Body)],
        ..crate::CommandSpec::DEFAULT
    });
    registry.insert(crate::CommandSpec {
        name: "stores",
        traits: Traits::DEFERS_BODY,
        arg_roles: &[(0, crate::ArgRole::Body)],
        ..crate::CommandSpec::DEFAULT
    });
    let definer = registry
        .resolve_invocation("definer", &["p", "{}", "{}"], None)
        .unwrap();
    assert_eq!(definer.authored_source_retains_callback(), Some(false));
    let stores = registry
        .resolve_invocation("stores", &["{}"], None)
        .unwrap();
    assert_eq!(stores.authored_source_retains_callback(), Some(true));
}

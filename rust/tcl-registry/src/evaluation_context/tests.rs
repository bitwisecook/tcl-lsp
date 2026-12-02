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
use crate::{Arity, CommandRegistry, CommandSpec, InvocationWord};

#[test]
fn missing_context_is_unknown_and_never_inferred_from_body_role() {
    let mut registry = CommandRegistry::from_surfaces(&[]);
    registry.insert(CommandSpec {
        name: "unmodelled",
        arity: Arity::exact(1),
        arg_roles: &[(0, ArgRole::Body)],
        ..CommandSpec::DEFAULT
    });
    let invocation = registry
        .resolve_invocation("unmodelled", &["body"], None)
        .unwrap();
    let contexts = invocation.argument_evaluation_contexts().unwrap();
    assert_eq!(contexts.len(), 1);
    assert_eq!(contexts[0].context, None);
    assert_eq!(contexts[0].interpreter, InterpreterScope::Any);
}

#[test]
fn authoritative_context_resolver_never_falls_back_to_caller_defaults() {
    fn unknown_context(arguments: InvocationArguments<'_>, _: usize) -> Option<EvaluationContext> {
        match arguments.literal_at(0) {
            Some("caller") => Some(EvaluationContext::INVOKING),
            None => Some(EvaluationContext {
                frame: EvaluationFrame::Unknown,
                ..EvaluationContext::INVOKING
            }),
            Some(_) => None,
        }
    }
    let descriptor = EvaluationContextSpec {
        resolver: Some(unknown_context),
        resolver_roles: &[ArgRole::Body],
        ..EvaluationContextSpec::CALLER
    };
    assert_eq!(
        descriptor.context_at(InvocationArguments::literals(&["absent"]), 0, ArgRole::Body),
        None
    );
    assert_eq!(
        descriptor
            .context_at(
                InvocationArguments::structured(&[InvocationWord::Dynamic]),
                0,
                ArgRole::Body
            )
            .unwrap()
            .frame,
        EvaluationFrame::Unknown
    );
}

#[test]
fn native_procedures_reject_direct_loop_codes_before_exposing_return_codes() {
    let script = r"proc direct {code} {$code}
proc returned {code} {return -code $code}
foreach code {break continue} {
    set directStatus [catch {direct $code} directResult]
    set returnedStatus [catch {returned $code} returnedResult]
    puts [list direct $code $directStatus $directResult]
    puts [list returned $code $returnedStatus $returnedResult]
    set visited {}
    foreach item {1 2} {
        lappend visited before$item
        returned $code
        lappend visited after$item
    }
    puts [list caller-loop $code $visited]
}
";
    let expected = "direct break 1 {invoked \"break\" outside of a loop}\n\
returned break 3 {}\n\
caller-loop break before1\n\
direct continue 1 {invoked \"continue\" outside of a loop}\n\
returned continue 4 {}\n\
caller-loop continue {before1 before2}";
    for interpreter in tcl_test_support::available_tclshs() {
        let output = tcl_test_support::run_script(&interpreter.path, script.as_bytes())
            .expect("execute native procedure completion reference")
            .strict_text()
            .expect("native procedure completion reference succeeds");
        assert_eq!(output, expected, "{}", interpreter.patchlevel);
    }
}

#[test]
fn authored_deferral_derives_resolved_compatibility_facts() {
    use crate::body_execution::{BodyExecutionSpec, DeferredExecutionSpec, DeferredTrigger};
    let mut registry = CommandRegistry::from_surfaces(&[]);
    registry.insert(CommandSpec {
        name: "deferred-probe",
        arity: Arity::exact(1),
        arg_roles: &[(0, ArgRole::Body)],
        body_execution: Some(BodyExecutionSpec::Deferred(DeferredExecutionSpec::global(
            DeferredTrigger::Channel,
        ))),
        ..CommandSpec::DEFAULT
    });
    let invocation = registry
        .resolve_invocation("deferred-probe", &["body"], None)
        .unwrap();
    assert!(
        invocation
            .semantics
            .traits
            .contains(crate::Traits::DEFERS_BODY)
    );
    assert_eq!(invocation.semantics.body_kind, crate::BodyKind::Structural);
    assert_eq!(
        invocation.authored_source_script_timing_at(0),
        Some(ScriptTiming::Deferred)
    );
    assert_eq!(
        crate::script_body_flow::script_body_flow(&invocation.facts()),
        crate::script_body_flow::ScriptBodyFlow::Deferred
    );
}

#[test]
fn explicit_body_override_retains_closed_caller_name_defaults() {
    let descriptor = EvaluationContextSpec {
        roles: &[RoleEvaluationContext {
            roles: &[ArgRole::Body],
            context: EvaluationContext {
                frame: EvaluationFrame::Global,
                ..EvaluationContext::INVOKING
            },
        }],
        ..EvaluationContextSpec::CALLER
    };
    let arguments = InvocationArguments::literals(&["name", "body"]);
    assert_eq!(
        descriptor.context_at(arguments, 0, ArgRole::Name),
        Some(EvaluationContext::REFERENCE)
    );
    assert_eq!(
        descriptor
            .context_at(arguments, 1, ArgRole::Body)
            .unwrap()
            .frame,
        EvaluationFrame::Global
    );
    assert_eq!(
        descriptor.context_at(arguments, 0, ArgRole::LambdaLiteral),
        None
    );
}

#[test]
fn global_variable_option_scope_overrides_a_broader_caller_context() {
    use crate::hover::{OptionSpec, OptionValue};
    const OPTIONS: &[OptionSpec] = &[OptionSpec {
        name: "-variable",
        value: OptionValue::global_var_name(),
        ..OptionSpec::DEFAULT
    }];
    let mut registry = CommandRegistry::from_surfaces(&[]);
    registry.insert(CommandSpec {
        name: "scoped-option-probe",
        arity: Arity::at_least(0),
        options: OPTIONS,
        evaluation_contexts: Some(EvaluationContextSpec::CALLER),
        ..CommandSpec::DEFAULT
    });
    let invocation = registry
        .resolve_invocation("scoped-option-probe", &["-variable", "x"], None)
        .unwrap();
    let contexts = invocation.argument_evaluation_contexts().unwrap();
    let context = contexts
        .iter()
        .find(|context| context.argument == 1)
        .unwrap()
        .context
        .unwrap();
    assert_eq!(context.frame, EvaluationFrame::Global);
    assert_eq!(context.timing, ScriptTiming::ReferenceOnly);
}

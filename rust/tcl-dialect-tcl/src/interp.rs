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

//! `interp` — create and manipulate Tcl interpreters.
use tcl_dialect::model::SpecSurface;
use tcl_dialect::surface;
use tcl_registry::prelude::*;
use tcl_registry::world_effect::{
    EffectAccess, EffectAccessMode, EffectFootprint, InterpreterScope, NamespaceScope,
    StaticEffectAccess, StaticEffectFootprint, StaticInterpreterScope, StaticNamespaceScope,
    StaticSubjectScope, SubjectScope,
};

const SIDE_EFFECTS: &[SideEffect] = &[SideEffect {
    target: SideEffectTarget::InterpState,
    // Some subcommands only read (`exists`, `issafe`, `aliases`, `hidden`,
    // `target`, a bare `limit`/`recursionlimit`/`debug` query, ...) and
    // others only write (`create`, `delete`, the `alias` create form,
    // `hide`, `expose`, `marktrusted`, `share`, `transfer`, a `limit`/
    // `cancel`/`debug`/`recursionlimit` set form, ...); this command-level
    // default declares the union across every subcommand, the same way
    // `open`'s FileIo effect declares both for its access-mode-dependent
    // read/write mix.
    reads: true,
    writes: true,
    ..SideEffect::DEFAULT
}];

// Alias forms select interpreter paths and change command bindings. They do
// not alter interpreter policy; lifecycle effects remain in their transitions.
const ALIAS_SIDE_EFFECTS: &[SideEffect] = &[SideEffect {
    target: SideEffectTarget::InterpState,
    reads: true,
    writes: false,
    ..SideEffect::DEFAULT
}];

const FORMS: &[FormSpec] = &[FormSpec {
    synopsis: "interp subcommand ?arg arg ...?",
    ..FormSpec::DEFAULT
}];

const INTERP_POLICY_EFFECT_COVERAGE: &[TransitionEffectCoverage] = &[
    TransitionEffectCoverage {
        source: WorldEffectWriteSource::LegacySideEffect(SideEffectTarget::InterpState),
        domains: &[WorldStateDomain::InterpreterPolicy],
    },
    TransitionEffectCoverage {
        source: WorldEffectWriteSource::DeclaredWorldEffect,
        domains: &[WorldStateDomain::InterpreterPolicy],
    },
];

const INTERP_CREATE_TRANSITION_DOMAINS: &[StateTransitionDomain] = &[
    StateTransitionDomain::CommandBindings,
    StateTransitionDomain::InterpreterTopology,
    StateTransitionDomain::InterpreterPolicy,
];

const INTERP_DELETE_TRANSITION_DOMAINS: &[StateTransitionDomain] = &[
    StateTransitionDomain::CommandBindings,
    StateTransitionDomain::Interpreters,
];

const INTERP_POLICY_TRANSITION_DOMAINS: &[StateTransitionDomain] =
    &[StateTransitionDomain::InterpreterPolicy];

const INTERP_VISIBILITY_TRANSITION_DOMAINS: &[StateTransitionDomain] = &[
    StateTransitionDomain::CommandBindings,
    StateTransitionDomain::InterpreterPolicy,
];

const INTERP_POLICY_DYNAMIC_EFFECTS: StaticEffectFootprint = StaticEffectFootprint {
    accesses: &[StaticEffectAccess::new(
        WorldStateDomain::InterpreterPolicy,
        EffectAccessMode::ReadWrite,
        StaticInterpreterScope::Any,
        StaticNamespaceScope::Any,
        StaticSubjectScope::Wildcard,
    )],
    callback: CallbackEffect::NONE,
};

const INTERP_CREATE_TRANSITIONS: StateTransitionDescriptor = StateTransitionDescriptor {
    logical_source_resolver: None,
    composition: StateTransitionComposition::Extend,
    success_resolver: None,
    resolver: Some(interp_create_state_transitions),
    argument_shape: StateTransitionArgumentShape::Positional,
    dynamic_widening: &[StateTransitionWideningRule {
        operands: StateTransitionOperandLayout::EveryArgument,
        domains: INTERP_CREATE_TRANSITION_DOMAINS,
    }],
    effect_coverage: INTERP_POLICY_EFFECT_COVERAGE,
    commit: StateTransitionCommit::OnOkOnly,
};

const INTERP_DELETE_TRANSITIONS: StateTransitionDescriptor = StateTransitionDescriptor {
    logical_source_resolver: None,
    composition: StateTransitionComposition::Extend,
    success_resolver: None,
    resolver: Some(interp_delete_state_transitions),
    argument_shape: StateTransitionArgumentShape::Independent,
    dynamic_widening: &[StateTransitionWideningRule {
        operands: StateTransitionOperandLayout::Strided {
            first: 1,
            stride: 1,
        },
        domains: INTERP_DELETE_TRANSITION_DOMAINS,
    }],
    effect_coverage: INTERP_POLICY_EFFECT_COVERAGE,
    // Tcl deletes the arguments left to right. A later missing path reports
    // an error after every earlier child has already disappeared.
    commit: StateTransitionCommit::MayCommitBeforeAbruptCompletion,
};

const INTERP_MARK_TRUSTED_TRANSITIONS: StateTransitionDescriptor = StateTransitionDescriptor {
    logical_source_resolver: None,
    composition: StateTransitionComposition::Extend,
    success_resolver: None,
    resolver: Some(interp_mark_trusted_state_transitions),
    argument_shape: StateTransitionArgumentShape::Positional,
    dynamic_widening: &[StateTransitionWideningRule {
        operands: StateTransitionOperandLayout::Indices(&[1]),
        domains: INTERP_POLICY_TRANSITION_DOMAINS,
    }],
    effect_coverage: INTERP_POLICY_EFFECT_COVERAGE,
    commit: StateTransitionCommit::OnOkOnly,
};

const INTERP_RECURSION_LIMIT_TRANSITIONS: StateTransitionDescriptor = StateTransitionDescriptor {
    logical_source_resolver: None,
    composition: StateTransitionComposition::Extend,
    success_resolver: None,
    resolver: Some(interp_recursion_limit_state_transitions),
    argument_shape: StateTransitionArgumentShape::Positional,
    dynamic_widening: &[StateTransitionWideningRule {
        operands: StateTransitionOperandLayout::Indices(&[1, 2]),
        domains: INTERP_POLICY_TRANSITION_DOMAINS,
    }],
    effect_coverage: INTERP_POLICY_EFFECT_COVERAGE,
    commit: StateTransitionCommit::OnOkOnly,
};

const INTERP_BGERROR_TRANSITIONS: StateTransitionDescriptor = StateTransitionDescriptor {
    logical_source_resolver: None,
    composition: StateTransitionComposition::Extend,
    success_resolver: None,
    resolver: Some(interp_bgerror_state_transitions),
    argument_shape: StateTransitionArgumentShape::Positional,
    dynamic_widening: &[StateTransitionWideningRule {
        operands: StateTransitionOperandLayout::Indices(&[1, 2]),
        domains: INTERP_POLICY_TRANSITION_DOMAINS,
    }],
    effect_coverage: INTERP_POLICY_EFFECT_COVERAGE,
    commit: StateTransitionCommit::OnOkOnly,
};

const INTERP_HIDE_TRANSITIONS: StateTransitionDescriptor = StateTransitionDescriptor {
    logical_source_resolver: None,
    composition: StateTransitionComposition::Extend,
    success_resolver: None,
    resolver: Some(interp_hide_state_transitions),
    argument_shape: StateTransitionArgumentShape::Positional,
    dynamic_widening: &[StateTransitionWideningRule {
        operands: StateTransitionOperandLayout::Indices(&[1, 2, 3]),
        domains: INTERP_VISIBILITY_TRANSITION_DOMAINS,
    }],
    effect_coverage: INTERP_POLICY_EFFECT_COVERAGE,
    commit: StateTransitionCommit::OnOkOnly,
};

const INTERP_EXPOSE_TRANSITIONS: StateTransitionDescriptor = StateTransitionDescriptor {
    logical_source_resolver: None,
    composition: StateTransitionComposition::Extend,
    success_resolver: None,
    resolver: Some(interp_expose_state_transitions),
    argument_shape: StateTransitionArgumentShape::Positional,
    dynamic_widening: &[StateTransitionWideningRule {
        operands: StateTransitionOperandLayout::Indices(&[1, 2, 3]),
        domains: INTERP_VISIBILITY_TRANSITION_DOMAINS,
    }],
    effect_coverage: INTERP_POLICY_EFFECT_COVERAGE,
    commit: StateTransitionCommit::OnOkOnly,
};

const INTERP_RECURSION_LIMIT_EFFECTS: WorldEffectDescriptor = WorldEffectDescriptor {
    composition: WorldEffectComposition::Extend,
    static_footprint: StaticEffectFootprint::EMPTY,
    resolver: Some(interp_recursion_limit_world_effects),
    source_resolver: None,
    dynamic_fallback: WorldEffectDynamicFallback::Declared(INTERP_POLICY_DYNAMIC_EFFECTS),
};

const INTERP_BGERROR_EFFECTS: WorldEffectDescriptor = WorldEffectDescriptor {
    composition: WorldEffectComposition::Extend,
    static_footprint: StaticEffectFootprint::EMPTY,
    resolver: Some(interp_bgerror_world_effects),
    source_resolver: None,
    dynamic_fallback: WorldEffectDynamicFallback::Declared(INTERP_POLICY_DYNAMIC_EFFECTS),
};

/// `interp create ?-safe? ?--? ?path?`, read as `Tcl_InterpObjCmd`'s
/// `create` arm reads it (`generic/tclInterp.c`): until `--`, a word starting
/// with `-` is an option, `-safe` or `--` by unique prefix; `--` takes the
/// next word as the path whatever it spells; and a word naming neither option
/// (`-` alone is ambiguous), or a second path, fails the command, which then
/// creates nothing. tclsh 8.4 through 9.1 agree on every shape:
///
/// * `interp create x -safe`, `-safe -- z`, `-s x` — safe `x` / `z` / `x`;
/// * `interp create -- -safe`, `-- --` — an unsafe child named `-safe` / `--`;
/// * `interp create n -bogus`, `-bogus x`, `-`, `a b`, `-- x -safe`, `x --` —
///   an error, and no child.
///
/// A computed word where an option could still stand may be `-safe`, `--`,
/// the path, or a failing option, so the child's path is unknown from there
/// on (and so is its safety, unless `-safe` came first: a later option can
/// only add it).
fn interp_create_state_transitions(arguments: InvocationArguments<'_>) -> StateTransitions {
    const OPTIONS: [&str; 2] = ["-safe", "--"];
    let failed = StateTransitions::default;
    let mut interpreter = None;
    let mut options_ended = false;
    let mut safety = ChildInterpreterSafety::Inherited;
    let mut index = 1;
    while index < arguments.len() {
        let Some(word) = arguments.get(index) else {
            return failed();
        };
        match word.literal() {
            Some(value) if !options_ended && value.starts_with('-') => {
                let mut named = OPTIONS.iter().filter(|option| option.starts_with(value));
                match (named.next(), named.next()) {
                    (Some(&"-safe"), None) => {
                        safety = ChildInterpreterSafety::Safe;
                        index += 1;
                        continue;
                    }
                    // `--` ends the options and takes the next word as the
                    // path, read below.
                    (Some(_), None) => {
                        options_ended = true;
                        index += 1;
                    }
                    _ => return failed(),
                }
            }
            None if !options_ended => {
                if safety != ChildInterpreterSafety::Safe {
                    safety = ChildInterpreterSafety::Unknown;
                }
                interpreter =
                    interpreter.or_else(|| TransitionSubject::from_argument(arguments, index));
                break;
            }
            _ => {}
        }
        if interpreter.is_some() {
            return failed();
        }
        interpreter = TransitionSubject::from_argument(arguments, index);
        index += 1;
    }
    let mut transitions = StateTransitions::default();
    transitions.push(StateTransition::Interpreter(
        InterpreterTransition::Create {
            interpreter,
            safety,
        },
    ));
    transitions
}

fn interp_delete_state_transitions(arguments: InvocationArguments<'_>) -> StateTransitions {
    let mut transitions = StateTransitions::default();
    // The first word is the resolved `delete` subcommand. Every later word is
    // one path, and Tcl processes those paths in source order.
    for index in 1..arguments.len() {
        if let Some(interpreter) = TransitionSubject::from_argument(arguments, index) {
            transitions.push(StateTransition::Interpreter(
                InterpreterTransition::Delete { interpreter },
            ));
        }
    }
    transitions
}

fn interp_mark_trusted_state_transitions(arguments: InvocationArguments<'_>) -> StateTransitions {
    let mut transitions = StateTransitions::default();
    if let Some(interpreter) = TransitionSubject::from_argument(arguments, 1) {
        transitions.push(StateTransition::Interpreter(
            InterpreterTransition::MarkTrusted { interpreter },
        ));
    }
    transitions
}

fn interp_recursion_limit_state_transitions(
    arguments: InvocationArguments<'_>,
) -> StateTransitions {
    let mut transitions = StateTransitions::default();
    // The two-word form only queries the current limit. Tcl changes policy
    // only when it receives the third word, the new limit.
    let (Some(interpreter), Some(limit)) = (
        TransitionSubject::from_argument(arguments, 1),
        TransitionSubject::from_argument(arguments, 2),
    ) else {
        return transitions;
    };
    transitions.push(StateTransition::Interpreter(
        InterpreterTransition::SetRecursionLimit { interpreter, limit },
    ));
    transitions
}

fn interp_bgerror_state_transitions(arguments: InvocationArguments<'_>) -> StateTransitions {
    let mut transitions = StateTransitions::default();
    // `interp bgerror path` returns the stored prefix. Supplying one changes
    // the future callback owner but does not invoke that prefix immediately.
    let (Some(interpreter), Some(handler)) = (
        TransitionSubject::from_argument(arguments, 1),
        TransitionSubject::from_argument(arguments, 2),
    ) else {
        return transitions;
    };
    transitions.push(StateTransition::Interpreter(
        InterpreterTransition::SetBackgroundError {
            interpreter,
            handler,
        },
    ));
    transitions
}

fn interp_hide_state_transitions(arguments: InvocationArguments<'_>) -> StateTransitions {
    interp_visibility_state_transitions(arguments, true)
}

fn interp_expose_state_transitions(arguments: InvocationArguments<'_>) -> StateTransitions {
    interp_visibility_state_transitions(arguments, false)
}

fn interp_visibility_state_transitions(
    arguments: InvocationArguments<'_>,
    hide: bool,
) -> StateTransitions {
    let mut transitions = StateTransitions::default();
    let (Some(interpreter), Some(first_name)) = (
        TransitionSubject::from_argument(arguments, 1),
        TransitionSubject::from_argument(arguments, 2),
    ) else {
        return transitions;
    };
    let second_name =
        TransitionSubject::from_argument(arguments, 3).unwrap_or_else(|| first_name.clone());
    let transition = if hide {
        InterpreterTransition::Hide {
            interpreter,
            visible: first_name,
            hidden: second_name,
        }
    } else {
        InterpreterTransition::Expose {
            interpreter,
            hidden: first_name,
            visible: second_name,
        }
    };
    transitions.push(StateTransition::Interpreter(transition));
    transitions
}

fn interp_policy_scope(arguments: InvocationArguments<'_>) -> InterpreterScope {
    match arguments.literal_at(1) {
        Some("") => InterpreterScope::Current,
        Some(path) => InterpreterScope::named(path),
        None => InterpreterScope::Any,
    }
}

fn interp_policy_effect(
    arguments: InvocationArguments<'_>,
    mode: EffectAccessMode,
) -> EffectFootprint {
    let mut footprint = EffectFootprint::default();
    footprint.add_access(EffectAccess::new(
        WorldStateDomain::InterpreterPolicy,
        mode,
        interp_policy_scope(arguments),
        NamespaceScope::Any,
        SubjectScope::Wildcard,
    ));
    footprint
}

fn interp_recursion_limit_world_effects(arguments: InvocationArguments<'_>) -> EffectFootprint {
    let mode = if arguments.len() >= 3 {
        EffectAccessMode::ReadWrite
    } else {
        EffectAccessMode::Read
    };
    interp_policy_effect(arguments, mode)
}

fn interp_bgerror_world_effects(arguments: InvocationArguments<'_>) -> EffectFootprint {
    let mode = if arguments.len() >= 3 {
        EffectAccessMode::ReadWrite
    } else {
        EffectAccessMode::Read
    };
    interp_policy_effect(arguments, mode)
}

/// `interp alias srcPath srcCmd targetPath targetCmd ?arg ...?` (create form) —
/// `targetCmd` (index 3, after the `alias` subcommand word) is a command prefix
/// invoked with the aliased command's runtime args appended to any baked
/// `?arg...?`, so the count is variadic (`Unknown`, referenced but not
/// arity-checked). The 2-arg query form (`interp alias srcPath srcCmd`) has no
/// target.
fn interp_alias_command_prefixes(args: CommandPrefixArguments<'_>) -> Vec<(u8, AppendedArity)> {
    if args.len() >= 4 {
        vec![(3, AppendedArity::Unknown)]
    } else {
        Vec::new()
    }
}

fn interp_alias_script_timing(
    args: tcl_registry::InvocationArguments<'_>,
) -> Vec<(u8, ScriptTiming)> {
    let Some(count) = args.exact_argv_len() else {
        return Vec::new();
    };
    (count >= 4)
        .then_some((3, ScriptTiming::Deferred))
        .into_iter()
        .collect()
}

/// `interp bgerror path ?cmdPrefix?` — the optional background-error handler
/// (index 1, after `bgerror`) is a command prefix invoked with the error
/// message + return options (variadic ⇒ `Unknown`).
fn interp_bgerror_command_prefixes(args: CommandPrefixArguments<'_>) -> Vec<(u8, AppendedArity)> {
    if args.len() >= 2 {
        vec![(1, AppendedArity::Unknown)]
    } else {
        Vec::new()
    }
}

fn interp_bgerror_script_timing(
    args: tcl_registry::InvocationArguments<'_>,
) -> Vec<(u8, ScriptTiming)> {
    let Some(count) = args.exact_argv_len() else {
        return Vec::new();
    };
    (count >= 2)
        .then_some((1, ScriptTiming::Deferred))
        .into_iter()
        .collect()
}

/// `limit`'s `limitType` (index 1, after `path`) takes one of these two
/// keywords — always a single bare word, never a list, so the index is
/// safe to close (contrast `open`'s access argument, which can be a
/// multi-flag list and so stays completion-only via `arg_values` alone).
///
/// The canonical spelling is `commands` (plural), not the manpage prose's
/// `command` (singular, "Command limits (of type command)" in the
/// RESOURCE LIMITS section of every one of tcl8.5/8.6/9.0/9.1's
/// TclCmd/interp.html — the doc text was never corrected). The real,
/// version-independent keyword is `commands`: `tclInterp.c`'s
/// `static const char *const limitTypes[] = { "commands", "time", NULL };`
/// is identical across the core-8-5-19, core-8-6-14, core-9-0-4, and
/// current `main` (9.1) source trees, and a live tclsh 8.6.14's own
/// error text confirms it (`bad limit type "xyz": must be commands or
/// time`). `command` (singular) still resolves — but only because it
/// happens to be a unique *prefix* of `commands`, the same
/// `arg_values_accept_prefix` path that also accepts `comm`/`c` below —
/// so listing the singular spelling as the canonical closed value was
/// backwards: it accepted the abbreviation while rejecting the literal
/// canonical word itself (`commands` is not a prefix of `command`).
const LIMIT_TYPE_VALUES: &[ArgValue] = &[
    ArgValue {
        value: "commands",
        detail: "Restrict the total number of Tcl commands the interpreter may execute.",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "time",
        detail: "Restrict how long the interpreter may run, as an absolute time.",
        ..ArgValue::DEFAULT
    },
];

// TclInterpInit registers the public dispatcher directly with no compileProc
// in every pinned C release. Selected members share that absence; body entry
// remains an independent runtime script-object boundary.
fn interp_hidden_evaluation_context(
    arguments: InvocationArguments<'_>,
    index: usize,
) -> Option<tcl_registry::evaluation_context::EvaluationContext> {
    use tcl_registry::evaluation_context::{EvaluationContext, EvaluationFrame};
    let count = arguments.exact_argv_len()?;
    if index == 0 || index >= count {
        return None;
    }
    let mut current = 1;
    let mut frame = EvaluationFrame::Invoking;
    let mut namespace = None;
    let mut global = false;
    while current < count {
        match arguments.literal_at(current) {
            Some("-global") => {
                global = true;
                current += 1;
            }
            Some("-namespace") => {
                namespace = u8::try_from(current + 1).ok();
                current += 2;
            }
            Some("--") => {
                current += 1;
                break;
            }
            Some(word) if word.starts_with('-') => return None,
            Some(_) => break,
            None => {
                return Some(EvaluationContext {
                    interpreter: BodyInterpreter::Argument(0),
                    frame: EvaluationFrame::Unknown,
                    ..EvaluationContext::INVOKING
                });
            }
        }
    }
    if namespace.is_some_and(|at| usize::from(at) == index) {
        return Some(EvaluationContext {
            interpreter: BodyInterpreter::Argument(0),
            ..EvaluationContext::REFERENCE
        });
    }
    if index < current {
        return None;
    }
    if global {
        frame = EvaluationFrame::Global;
    } else if let Some(at) = namespace {
        frame = EvaluationFrame::NamespaceArgument(at);
    }
    Some(EvaluationContext {
        interpreter: BodyInterpreter::Argument(0),
        frame,
        ..EvaluationContext::INVOKING
    })
}

const NATIVE_INTERP: tcl_registry::native_compilation::NativeCompilationSpec =
    tcl_registry::native_compilation::NativeCompilationSpec {
        grammar: tcl_registry::native_compilation::NativeCompilationGrammar::NoHook,
        operation: tcl_registry::SemanticOperationId::Invoke,
        body: tcl_registry::native_compilation::NativeBodyCompilation::ScriptObject,
    };

static SUBCOMMANDS: &[SubCommand] = &[
    SubCommand {
        native_compilation: Some(NATIVE_INTERP),
        name: "alias",
        evaluation_contexts: Some(tcl_registry::evaluation_context::EvaluationContextSpec {
            roles: &[tcl_registry::evaluation_context::RoleEvaluationContext {
                roles: &[ArgRole::CommandPrefix],
                context: tcl_registry::evaluation_context::EvaluationContext {
                    interpreter: BodyInterpreter::Argument(2),
                    ..tcl_registry::evaluation_context::EvaluationContext::DEFERRED_GLOBAL
                },
            }],
            arguments: &[
                (
                    1,
                    tcl_registry::evaluation_context::EvaluationContext {
                        interpreter: BodyInterpreter::Argument(0),
                        frame: tcl_registry::evaluation_context::EvaluationFrame::Global,
                        ..tcl_registry::evaluation_context::EvaluationContext::REFERENCE
                    },
                ),
                (
                    3,
                    tcl_registry::evaluation_context::EvaluationContext {
                        interpreter: BodyInterpreter::Argument(2),
                        ..tcl_registry::evaluation_context::EvaluationContext::DEFERRED_GLOBAL
                    },
                ),
            ],
            ..tcl_registry::evaluation_context::EvaluationContextSpec::EMPTY
        }),
        // Alias installation records a deferred command prefix. The handler
        // does not evaluate that prefix; command-table transitions retain its
        // actual interpreter/slot/prefix obligations independently of compilation.
        successful_handler: Some(
            tcl_registry::native_compilation::SuccessfulHandlerSpec::CommandBindingTransition,
        ),
        arity: Arity::at_least(2),
        detail: "Manage command aliases.",
        synopsis: "interp alias path cmd",
        return_type: Some(TclType::List),
        command_prefix_resolver: Some(interp_alias_command_prefixes),
        script_timing_resolver: Some(interp_alias_script_timing),
        analyser_hook: Some(tcl_registry::hooks::AnalyserHookId::InterpAlias),
        side_effects: tcl_registry::knowledge::Knowledge::declared(ALIAS_SIDE_EFFECTS),
        world_effects: tcl_registry::knowledge::Knowledge::Partial(WorldEffectDescriptor::EMPTY),
        state_transitions: tcl_registry::knowledge::Knowledge::Partial(
            tcl_registry::state_transition::command_binding::CREATES_ALIASES,
        ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        native_compilation: Some(NATIVE_INTERP),
        name: "aliases",
        arity: Arity::new(0, 1),
        detail: "List aliases.",
        synopsis: "interp aliases ?path?",
        return_type: Some(TclType::List),
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        native_compilation: Some(NATIVE_INTERP),
        name: "bgerror",
        evaluation_contexts: Some(tcl_registry::evaluation_context::EvaluationContextSpec {
            roles: &[tcl_registry::evaluation_context::RoleEvaluationContext {
                roles: &[ArgRole::CommandPrefix],
                context: tcl_registry::evaluation_context::EvaluationContext {
                    interpreter: BodyInterpreter::Argument(0),
                    ..tcl_registry::evaluation_context::EvaluationContext::DEFERRED_GLOBAL
                },
            }],
            arguments: &[(
                1,
                tcl_registry::evaluation_context::EvaluationContext {
                    interpreter: BodyInterpreter::Argument(0),
                    ..tcl_registry::evaluation_context::EvaluationContext::DEFERRED_GLOBAL
                },
            )],
            ..tcl_registry::evaluation_context::EvaluationContextSpec::EMPTY
        }),
        // Added in Tcl 8.5 (TIP 221).
        surface: Some(SpecSurface::TCL85_PLUS),
        arity: Arity::new(1, 2),
        detail: "Get or set background error handler.",
        synopsis: "interp bgerror path ?cmdPrefix?",
        return_type: Some(TclType::String),
        command_prefix_resolver: Some(interp_bgerror_command_prefixes),
        script_timing_resolver: Some(interp_bgerror_script_timing),
        world_effects: tcl_registry::knowledge::Knowledge::Partial(INTERP_BGERROR_EFFECTS),
        state_transitions: tcl_registry::knowledge::Knowledge::Partial(INTERP_BGERROR_TRANSITIONS),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        native_compilation: Some(NATIVE_INTERP),
        name: "cancel",
        // Added in Tcl 8.6 (TIP 285).
        surface: Some(SpecSurface::TCL86_PLUS),
        // Positional arity is `?path? ?result?` only (0..=2); the
        // `-unwind`/`--` option words are consumed by the leading-option
        // skip, not counted here (same convention as `create` below). A
        // prior `Arity::at_least(0)` accepted an unbounded tail and masked
        // a genuine extra-argument error — confirmed against tclsh 8.6.14:
        // a path plus two more words raises a "wrong # args: should be
        // interp cancel ?-unwind? ?--? ?path? ?result?" error, and a bare
        // `interp cancel` (0 words) is valid (it cancels the invoking
        // interpreter's own evaluation).
        arity: Arity::new(0, 2).with_positionals(),
        detail: "Cancel a script evaluation.",
        synopsis: "interp cancel ?-unwind? ?--? ?path? ?result?",
        return_type: Some(TclType::String),
        options: const {
            &[
                OptionSpec {
                    name: "-unwind",
                    value: OptionValue::flag(),
                    detail: "Unwind the evaluation stack without regard to any intervening catch, rather than stopping at the first enclosing one.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "--",
                    value: OptionValue::flag(),
                    detail: "Marks the end of switches; needed when path itself looks like a switch (e.g. -safe).",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
            ]
        },
        ..SubCommand::DEFAULT
    },
    SubCommand {
        native_compilation: Some(NATIVE_INTERP),
        name: "create",
        // Positional arity is `?name?` only (0..=1). C examines every word
        // and reads a `-` word as a flag until `--`, before or after the
        // path (tclsh 8.4.20 to 9.1.0: `interp create x -safe` makes a safe
        // `x`; `interp create a b` is `wrong # args`), so the option words
        // are not counted wherever they sit.
        arity: Arity::new(0, 1).with_positionals(),
        option_placement: tcl_registry::spec::OptionPlacement::Anywhere,
        detail: "Create a child interpreter.",
        synopsis: "interp create ?-safe? ?--? ?name?",
        // `interp create NAME` binds NAME as the child interpreter's command
        // (`NAME eval {…}` dispatches on it).  Index 0 is after the `create`
        // word; a `-safe` / `--` flag there (or a missing, auto-generated
        // name) is skipped by the consumer.
        defines_command_at: Some(0),
        return_type: Some(TclType::String),
        options: const {
            &[
                OptionSpec {
                    name: "-safe",
                    value: OptionValue::flag(),
                    detail: "",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "--",
                    value: OptionValue::flag(),
                    detail: "",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
            ]
        },
        analyser_hook: Some(tcl_registry::hooks::AnalyserHookId::InterpCreate),
        world_effects: tcl_registry::knowledge::Knowledge::Partial(WorldEffectDescriptor::EMPTY),
        state_transitions: tcl_registry::knowledge::Knowledge::Partial(INTERP_CREATE_TRANSITIONS),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        native_compilation: Some(NATIVE_INTERP),
        name: "debug",
        // Added in Tcl 8.5, not 8.6: the tcl8.5/TclCmd/interp.html SYNOPSIS
        // and body both already document `interp debug path ?-frame
        // ?bool??`, and it is absent from the 8.4 SYNOPSIS.
        surface: Some(SpecSurface::TCL85_PLUS),
        // Positional arity is `path` plus the inline `-frame ?bool?` pair —
        // 1 to 3 raw words. `-frame` sits after the required `path`, so
        // (unlike `create`'s leading `-safe`/`--`) it is never stripped by
        // the leading-option skip and must be counted directly. Confirmed
        // against tclsh 8.6.14: `path`, `path -frame`, and `path -frame
        // $bool` all succeed, while a fourth trailing word raises a
        // "wrong # args: should be interp debug path ?-frame ?bool??" error.
        arity: Arity::new(1, 3),
        detail: "Get or set debug mode.",
        synopsis: "interp debug path ?-frame ?bool??",
        return_type: Some(TclType::String),
        options: const {
            &[OptionSpec {
                name: "-frame",
                value: OptionValue::boolean(),
                detail: "Enable exact per-command file/line tracking for `info frame` in the target interpreter (slower execution). Given with no value, only reports the current setting. Once turned on, cannot be turned back off.",
                surface: None,
                aliases: &[],
                lifecycle: Lifecycle::UNSPECIFIED,
                min_abbrev: None,
                effect: None,
            }]
        },
        ..SubCommand::DEFAULT
    },
    SubCommand {
        native_compilation: Some(NATIVE_INTERP),
        name: "delete",
        traits: Traits::FIRE_AND_FORGET_TEARDOWN,
        arity: Arity::at_least(0),
        detail: "Delete interpreters.",
        synopsis: "interp delete ?path ...?",
        // `Tcl_InterpObjCmd` (tclInterp.c, `OPT_DELETE` arm) tears the
        // child interpreter down (`Tcl_DeleteInterp`) and errors when the
        // path no longer names one — `catch {interp delete $child}` is the
        // documented fire-and-forget idiom the W302 suppression keys off.
        destructive: true,
        return_type: Some(TclType::String),
        analyser_hook: Some(tcl_registry::hooks::AnalyserHookId::InterpDelete),
        world_effects: tcl_registry::knowledge::Knowledge::Partial(WorldEffectDescriptor::EMPTY),
        state_transitions: tcl_registry::knowledge::Knowledge::Partial(INTERP_DELETE_TRANSITIONS),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        native_compilation: Some(NATIVE_INTERP),
        name: "eval",
        evaluation_contexts: Some(tcl_registry::evaluation_context::EvaluationContextSpec {
            roles: &[tcl_registry::evaluation_context::RoleEvaluationContext {
                roles: &[ArgRole::Body],
                context: tcl_registry::evaluation_context::EvaluationContext {
                    interpreter: BodyInterpreter::Argument(0),
                    frame: tcl_registry::evaluation_context::EvaluationFrame::Global,
                    ..tcl_registry::evaluation_context::EvaluationContext::INVOKING
                },
            }],
            ..tcl_registry::evaluation_context::EvaluationContextSpec::EMPTY
        }),
        arity: Arity::at_least(2),
        detail: "Evaluate script in another interpreter.",
        synopsis: "interp eval path arg ?arg ...?",
        return_type: Some(TclType::String),
        arg_roles: &[(1, ArgRole::Body)],
        // The complete post-command argv includes the resolved `eval`
        // subcommand at index zero, followed by the interpreter path.
        body_interpreter: BodyInterpreter::Argument(1),
        // The script runs in a *child* interpreter — a separate command /
        // variable space — so the analyser opens an isolated scope for it
        // rather than merging the child's definitions into the parent (a
        // parent `rename foo` must not edit a child `proc foo`).
        analyser_hook: Some(tcl_registry::hooks::AnalyserHookId::InterpEval),
        // Runs an arbitrary script — dynamic-dispatch consumers (memory-SSA
        // clobber classification, side-effect analysis) key off this.  The
        // trailing words concatenate into the script (`Tcl_ConcatObj`), so
        // the eval-family trait applies too.
        traits: Traits::EVALUATES_CODE.union(Traits::SCRIPT_CONCATENATES_ARGS),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        native_compilation: Some(NATIVE_INTERP),
        name: "exists",
        // `path` is optional in every release: `interp exists` with no path
        // returns 1 (the current interpreter always exists).
        arity: Arity::new(0, 1),
        detail: "Check if interpreter exists.",
        synopsis: "interp exists ?path?",
        return_type: Some(TclType::Boolean),
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        native_compilation: Some(NATIVE_INTERP),
        name: "expose",
        evaluation_contexts: Some(tcl_registry::evaluation_context::EvaluationContextSpec {
            arguments: &[(
                1,
                tcl_registry::evaluation_context::EvaluationContext {
                    interpreter: BodyInterpreter::Argument(0),
                    frame: tcl_registry::evaluation_context::EvaluationFrame::Global,
                    ..tcl_registry::evaluation_context::EvaluationContext::REFERENCE
                },
            )],
            ..tcl_registry::evaluation_context::EvaluationContextSpec::EMPTY
        }),
        arity: Arity::new(2, 3),
        detail: "Expose a hidden command.",
        synopsis: "interp expose path hiddenCmdName ?exposedCmdName?",
        return_type: Some(TclType::String),
        analyser_hook: Some(tcl_registry::hooks::AnalyserHookId::InterpExpose),
        world_effects: tcl_registry::knowledge::Knowledge::Partial(WorldEffectDescriptor::EMPTY),
        state_transitions: tcl_registry::knowledge::Knowledge::Partial(INTERP_EXPOSE_TRANSITIONS),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        native_compilation: Some(NATIVE_INTERP),
        name: "hidden",
        // `path` is optional (`interp hidden` lists the current interpreter's
        // hidden commands).
        arity: Arity::new(0, 1),
        detail: "List hidden commands.",
        synopsis: "interp hidden ?path?",
        return_type: Some(TclType::List),
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        native_compilation: Some(NATIVE_INTERP),
        name: "hide",
        evaluation_contexts: Some(tcl_registry::evaluation_context::EvaluationContextSpec {
            arguments: &[(
                1,
                tcl_registry::evaluation_context::EvaluationContext {
                    interpreter: BodyInterpreter::Argument(0),
                    frame: tcl_registry::evaluation_context::EvaluationFrame::Global,
                    ..tcl_registry::evaluation_context::EvaluationContext::REFERENCE
                },
            )],
            ..tcl_registry::evaluation_context::EvaluationContextSpec::EMPTY
        }),
        arity: Arity::new(2, 3),
        detail: "Hide a command.",
        synopsis: "interp hide path exposedCmdName ?hiddenCmdName?",
        return_type: Some(TclType::String),
        analyser_hook: Some(tcl_registry::hooks::AnalyserHookId::InterpHide),
        world_effects: tcl_registry::knowledge::Knowledge::Partial(WorldEffectDescriptor::EMPTY),
        state_transitions: tcl_registry::knowledge::Knowledge::Partial(INTERP_HIDE_TRANSITIONS),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        native_compilation: Some(NATIVE_INTERP),
        name: "invokehidden",
        evaluation_contexts: Some(tcl_registry::evaluation_context::EvaluationContextSpec {
            resolver: Some(interp_hidden_evaluation_context),
            resolver_roles: &[
                ArgRole::Value,
                ArgRole::Name,
                ArgRole::CommandName,
                ArgRole::CommandPrefix,
                ArgRole::Body,
            ],
            ..tcl_registry::evaluation_context::EvaluationContextSpec::EMPTY
        }),
        // C Tcl's InterpObjCmd scans from objv[3], after the path at objv[2]:
        // retained tclInterp.c 8.6.18, case OPT_INVOKEHID.
        // The prefix is data even when its value is computed or dash-leading.
        option_prefix_words: 1,
        // Positional arity is `path hiddenCmdName` plus an unbounded
        // `?arg ...?` tail; `-namespace`/`-global`/`--` sit after `path`
        // (not leading), but since the tail is already open-ended their
        // presence never changes the bound, so no arity fix is needed here
        // the way `debug`/`limit`/`cancel` needed one.
        arity: Arity::at_least(2),
        detail: "Invoke a hidden command.",
        synopsis: "interp invokehidden path ?-option ...? hiddenCmdName ?arg ...?",
        return_type: Some(TclType::String),
        options: const {
            &[
                OptionSpec {
                    name: "-global",
                    value: OptionValue::flag(),
                    detail: "Invoke the hidden command at the global level in the target interpreter, instead of the current call frame.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "-namespace",
                    value: OptionValue::name("ns"),
                    // 8.4's `interp invokehidden path ?-global? hiddenCmdName
                    // ?arg ...?` only ever took `-global`; `-namespace` and
                    // `--` (below) first appear in the 8.5 SYNOPSIS's
                    // `?-option ...?` rewrite (confirmed by direct fetch of
                    // both tcl8.4/TclCmd/interp.html and
                    // tcl8.5/TclCmd/interp.html).
                    surface: Some(SpecSurface::TCL85_PLUS),
                    detail: "Namespace in which to invoke the hidden command. Ignored if -global is also given.",
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "--",
                    value: OptionValue::flag(),
                    surface: Some(SpecSurface::TCL85_PLUS),
                    detail: "Marks the end of switches, so hiddenCmdName may itself start with -.",
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
            ]
        },
        ..SubCommand::DEFAULT
    },
    SubCommand {
        native_compilation: Some(NATIVE_INTERP),
        name: "issafe",
        // `path` is optional (`interp issafe` reports on the current
        // interpreter).
        arity: Arity::new(0, 1),
        detail: "Check if interpreter is safe.",
        synopsis: "interp issafe ?path?",
        return_type: Some(TclType::Boolean),
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        native_compilation: Some(NATIVE_INTERP),
        name: "limit",
        option_prefix_words: 2,
        evaluation_contexts: Some(tcl_registry::evaluation_context::EvaluationContextSpec {
            roles: &[tcl_registry::evaluation_context::RoleEvaluationContext {
                roles: &[ArgRole::Body, ArgRole::CommandPrefix],
                context: tcl_registry::evaluation_context::EvaluationContext {
                    interpreter: BodyInterpreter::Current,
                    ..tcl_registry::evaluation_context::EvaluationContext::DEFERRED_GLOBAL
                },
            }],
            ..tcl_registry::evaluation_context::EvaluationContextSpec::EMPTY
        }),
        // Added in Tcl 8.5 (TIP 143).
        surface: Some(SpecSurface::TCL85_PLUS),
        // Positional words after `path limitType` come in `-option value`
        // pairs, with one exception: a lone trailing `-option` (querying
        // just that option) is also valid. Valid total word counts are
        // therefore 2 (bare query), 3 (single-option query), then the even
        // progression 4, 6, 8, ... (one or more full pairs) — never 5, 7,
        // 9, .... Confirmed against tclsh 8.6.14: 2, 3, 4, and 6 all
        // succeed, while 5 raises a "wrong # args" error.
        arity: Arity::stepped(2, Arity::UNLIMITED, 2).with_also_exact(3),
        detail: "Get or set resource limits.",
        synopsis: "interp limit path limitType ?-option? ?value ...?",
        return_type: Some(TclType::String),
        options: const {
            &[
                OptionSpec {
                    name: "-command",
                    value: OptionValue::deferred_script(),
                    detail: "Script run in the global namespace of the interpreter that set this option, invoked when the limited interpreter's limit is exceeded; may extend the limit to let evaluation continue. Common to both limit types.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "-granularity",
                    value: OptionValue::value("n"),
                    detail: "How often, relative to the interpreter's consistent-state checkpoints, the limit is actually checked. Common to both limit types.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "-milliseconds",
                    value: OptionValue::value("ms"),
                    detail: "Millisecond offset applied after -seconds. Only meaningful for the time limit type, given alongside -seconds.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "-seconds",
                    value: OptionValue::value("epochSeconds"),
                    detail: "Epoch seconds (as from clock seconds) at which the time limit fires. Empty string clears the time limit. Only meaningful for the time limit type.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
                OptionSpec {
                    name: "-value",
                    value: OptionValue::value("count"),
                    detail: "Number of commands the interpreter may execute before the command limit fires. Empty string clears the command limit. Only meaningful for the command limit type.",
                    surface: None,
                    aliases: &[],
                    lifecycle: Lifecycle::UNSPECIFIED,
                    min_abbrev: None,
                    effect: None,
                },
            ]
        },
        arg_values: &[(1, LIMIT_TYPE_VALUES)],
        closed_value_args: &[1],
        // Confirmed against tclsh 8.6.14: `interp limit $i comm` and even
        // `interp limit $i c` both resolve as `commands` (same unique-prefix
        // ensemble dispatch as `chan close`'s direction argument).
        arg_values_accept_prefix: true,
        ..SubCommand::DEFAULT
    },
    SubCommand {
        native_compilation: Some(NATIVE_INTERP),
        name: "marktrusted",
        arity: Arity::exact(1),
        detail: "Mark interpreter as trusted.",
        synopsis: "interp marktrusted path",
        return_type: Some(TclType::String),
        world_effects: tcl_registry::knowledge::Knowledge::Partial(WorldEffectDescriptor::EMPTY),
        state_transitions: tcl_registry::knowledge::Knowledge::Partial(
            INTERP_MARK_TRUSTED_TRANSITIONS,
        ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        native_compilation: Some(NATIVE_INTERP),
        name: "recursionlimit",
        arity: Arity::new(1, 2),
        detail: "Get or set recursion limit.",
        synopsis: "interp recursionlimit path ?newlimit?",
        return_type: Some(TclType::Int),
        world_effects: tcl_registry::knowledge::Knowledge::Partial(INTERP_RECURSION_LIMIT_EFFECTS),
        state_transitions: tcl_registry::knowledge::Knowledge::Partial(
            INTERP_RECURSION_LIMIT_TRANSITIONS,
        ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        native_compilation: Some(NATIVE_INTERP),
        name: "set",
        evaluation_contexts: Some(tcl_registry::evaluation_context::EvaluationContextSpec {
            arguments: &[(
                1,
                tcl_registry::evaluation_context::EvaluationContext {
                    interpreter: BodyInterpreter::Argument(0),
                    frame: tcl_registry::evaluation_context::EvaluationFrame::Global,
                    ..tcl_registry::evaluation_context::EvaluationContext::REFERENCE
                },
            )],
            ..tcl_registry::evaluation_context::EvaluationContextSpec::EMPTY
        }),
        // Brand new in Tcl 9.1: absent from the 9.0.4 SYNOPSIS and body,
        // present in the 9.1b0 SYNOPSIS and body as `interp set path
        // varName ?value?` / `child set varName ?value?`. Also confirmed
        // absent from Tcl 8.6.14: `interp set $child foo bar` raises
        // `bad option "set": must be alias, aliases, bgerror, cancel,
        // children, create, debug, delete, eval, exists, expose, hide,
        // hidden, issafe, invokehidden, limit, marktrusted,
        // recursionlimit, slaves, share, target, or transfer` — no `set`
        // in that list.
        surface: Some(SpecSurface::TCL91),
        arity: Arity::new(2, 3),
        detail: "Read or write a variable in another interpreter.",
        synopsis: "interp set path varName ?value?",
        return_type: Some(TclType::String),
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            target: SideEffectTarget::Variable,
            reads: true,
            writes: true,
            ..SideEffect::DEFAULT
        }]),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        native_compilation: Some(NATIVE_INTERP),
        name: "share",
        arity: Arity::exact(3),
        detail: "Share a channel.",
        synopsis: "interp share srcPath channelId destPath",
        return_type: Some(TclType::String),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        native_compilation: Some(NATIVE_INTERP),
        name: "target",
        evaluation_contexts: Some(tcl_registry::evaluation_context::EvaluationContextSpec {
            arguments: &[(
                1,
                tcl_registry::evaluation_context::EvaluationContext {
                    interpreter: BodyInterpreter::Argument(0),
                    frame: tcl_registry::evaluation_context::EvaluationFrame::Global,
                    ..tcl_registry::evaluation_context::EvaluationContext::REFERENCE
                },
            )],
            ..tcl_registry::evaluation_context::EvaluationContextSpec::EMPTY
        }),
        arity: Arity::exact(2),
        detail: "Get alias target.",
        synopsis: "interp target path alias",
        // The result is either the empty list (for an alias targeting the
        // invoking interpreter) or `{targetPath targetCmd}`.  It is not an
        // arbitrary string; callers may safely consume it as Tcl-list data.
        return_type: Some(TclType::List),
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        native_compilation: Some(NATIVE_INTERP),
        name: "transfer",
        arity: Arity::exact(3),
        detail: "Transfer a channel.",
        synopsis: "interp transfer srcPath channelId destPath",
        return_type: Some(TclType::String),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        native_compilation: Some(NATIVE_INTERP),
        name: "slaves",
        // `children` was added in Tcl 8.6 as the preferred spelling. Tcl
        // 9.0.4 still accepts `slaves` even though interp(n) documents only
        // `children`, so this is a deprecation, not a Tcl-9 retirement.
        surface: Some(SpecSurface::ALL_TCL),
        lifecycle: Lifecycle {
            deprecated: Some("8.6"),
            deprecation_fix: Some(DeprecationFixHook::ReplaceMatchedWord {
                replacement: "children",
                description: "Replace deprecated 'slaves' with 'children'",
                safety: DeprecationFixSafety::SemanticsEquivalent,
            }),
            ..Lifecycle::UNSPECIFIED
        },
        arity: Arity::new(0, 1),
        detail: "Returns a Tcl list of the names of all the child interpreters.",
        synopsis: "interp slaves ?path?",
        return_type: Some(TclType::List),
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        native_compilation: Some(NATIVE_INTERP),
        name: "children",
        // Added in Tcl 8.6 (child/parent terminology; the preferred name for
        // the older `interp slaves`).
        surface: Some(SpecSurface::TCL86_PLUS),
        arity: Arity::new(0, 1),
        detail: "Returns a Tcl list of the names of all the child interpreters associated with the interpreter identified by path.",
        synopsis: "interp children ?path?",
        return_type: Some(TclType::List),
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        ..SubCommand::DEFAULT
    },
];

fn jim_interp_create_transitions(arguments: InvocationArguments<'_>) -> StateTransitions {
    let mut transitions = StateTransitions::default();
    if arguments.exact_argv_len() == Some(0) {
        transitions.push(StateTransition::Interpreter(
            InterpreterTransition::Create {
                interpreter: None,
                safety: ChildInterpreterSafety::Inherited,
            },
        ));
    }
    transitions
}

/// Jim's interpreter command is a factory, rather than the C ensemble.
pub fn jim_spec() -> CommandSpec {
    CommandSpec {
        native_compilation: Some(NATIVE_INTERP),
        name: "interp",
        surface: Some(surface![SpecSurface::core_in(
            tcl_dialect::model::Family::Jim,
            &[("0.84", None)]
        )]),
        arity: Arity::exact(0),
        traits: Traits::NOT_PROC_FACTORY | Traits::REFLECTS_COMMAND_NAMES,
        forms: &[FormSpec {
            synopsis: "interp",
            ..FormSpec::DEFAULT
        }],
        side_effects: tcl_registry::knowledge::Knowledge::declared(SIDE_EFFECTS),
        state_transitions: tcl_registry::knowledge::Knowledge::Partial(StateTransitionDescriptor {
            logical_source_resolver: None,
            success_resolver: None,
            resolver: Some(jim_interp_create_transitions),
            ..StateTransitionDescriptor::EMPTY
        }),
        ..CommandSpec::DEFAULT
    }
}

pub fn spec() -> CommandSpec {
    CommandSpec {
        native_compilation: Some(NATIVE_INTERP),
        name: "interp",
        runtime_backing: RuntimeBacking::shipped("interp"),
        surface: Some(SpecSurface::ALL_TCL),
        traits: Traits::NOT_PROC_FACTORY
            | Traits::BYTE_COMPILED
            | Traits::LANGUAGE_KEYWORD
            | Traits::DYNAMIC_EVAL_BODY
            // `interp alias` / `hide` / `expose` / `invokehidden` all take
            // command identities as data (and an alias makes an external
            // name reach a script-defined proc), so command names are
            // observable wherever `interp` is used.
            | Traits::REFLECTS_COMMAND_NAMES,
        arity: Arity::at_least(1),
        subcommands: SUBCOMMANDS,
        hover: Some(HoverSnippet {
            summary: "Create and manipulate Tcl interpreters.",
            synopsis: &["interp subcommand ?arg arg ...?"],
            snippet: "A child interpreter has its own namespace for commands, procedures, and variables, and connects back to its creator only through aliases (a command in the child that invokes a command in its parent or a sibling), shared environment variables, and resource-limit callbacks. `interp create -safe` creates a safe interpreter: dangerous commands such as exec, open, source, and socket are hidden rather than removed, so only a trusted ancestor can still reach them, via `interp invokehidden`. Tcl 8.6 added the preferred parent/child spelling (`interp children`) alongside the older `interp slaves`; Tcl 9.0 documents only `children`, but still accepts the legacy `slaves` compatibility spelling.",
            source: "Tcl interp(n)",
            examples: "set child [interp create -safe]\ninterp alias $child log {} puts\ninterp eval $child {log \"hello from the child\"}\ninterp delete $child",
            return_value: "Varies by subcommand: a boolean for exists/issafe, a list for aliases/hidden/children (or slaves), the new interpreter's name for create, or the evaluated script's result for eval; most state-changing subcommands (delete, hide, expose, marktrusted, share, transfer) return an empty string.",
        }),
        // `interp eval` / `interp invokehidden` run code in
        // another interpreter — cross-interp code injection (T105).
        taint_interp_eval_subcommands: &["eval", "invokehidden"],
        forms: FORMS,
        side_effects: tcl_registry::knowledge::Knowledge::declared(SIDE_EFFECTS),
        ..CommandSpec::DEFAULT
    }
}

pub fn init_auto_path_spec() -> CommandSpec {
    CommandSpec {
        name: "tcl::InitAutoPath",
        hover: Some(HoverSnippet {
            summary: "Initialise Tcl's automatic package search paths.",
            synopsis: &["::tcl::InitAutoPath"],
            snippet: "Internal Tcl 9.1 startup worker. In a safe interpreter, creates an empty global auto_path only if it is absent and otherwise preserves it, then returns. In an unsafe interpreter, adds library and package paths to auto_path, initialises it from TCLLIBPATH only when absent, and adds the library encoding directory to the encoding search path. The startup script invokes this worker; it is not a public interp subcommand.",
            source: "Tcl 9.1 generic/tclInterp.c: InitAutoPathObjCmd; library/init.tcl",
            examples: "info commands ::tcl::InitAutoPath",
            return_value: "Standard Tcl command result.",
        }),
        native_compilation: Some(tcl_registry::native_compilation::NativeCompilationSpec {
            grammar: tcl_registry::native_compilation::NativeCompilationGrammar::NoHook,
            operation: tcl_registry::SemanticOperationId::Invoke,
            body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
        }),
        runtime_backing: RuntimeBacking::shipped("tcl::InitAutoPath"),
        surface: Some(SpecSurface::TCL91),
        arity: Arity::exact(0),
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            target: SideEffectTarget::Variable,
            reads: true,
            writes: true,
            ..SideEffect::DEFAULT
        }]),
        ..CommandSpec::DEFAULT
    }
}

#[cfg(test)]
mod tests {
    use tcl_dialect::model::{Family, SurfaceQuery};

    use super::*;
    use tcl_registry::{CommandRegistry, InvocationWord, InvocationWordKind, InvocationWords};

    #[test]
    fn create_keeps_inherited_and_safe_policy_distinct() {
        crate::install_test_surface();
        let inherited =
            INTERP_CREATE_TRANSITIONS.resolve(InvocationArguments::literals(&["create", "child"]));
        let safe = INTERP_CREATE_TRANSITIONS
            .resolve(InvocationArguments::literals(&["create", "-safe", "child"]));

        assert!(matches!(
            &inherited.facts()[0].transition,
            StateTransition::Interpreter(InterpreterTransition::Create {
                interpreter: Some(TransitionSubject::LocatedLiteral { value: path, .. }),
                safety: ChildInterpreterSafety::Inherited,
            }) if path == "child"
        ));
        assert!(matches!(
            &safe.facts()[0].transition,
            StateTransition::Interpreter(InterpreterTransition::Create {
                interpreter: Some(TransitionSubject::LocatedLiteral { value: path, .. }),
                safety: ChildInterpreterSafety::Safe,
            }) if path == "child"
        ));
    }

    /// The creation `Tcl_InterpObjCmd` performs for `interp create WORDS…`:
    /// the child's literal path (or `None`) and its safety, or `None` when
    /// the command fails and creates nothing.
    fn created(words: &[&str]) -> Option<(Option<String>, ChildInterpreterSafety)> {
        let arguments: Vec<&str> = std::iter::once("create")
            .chain(words.iter().copied())
            .collect();
        let transitions =
            INTERP_CREATE_TRANSITIONS.resolve(InvocationArguments::literals(&arguments));
        transitions
            .facts()
            .iter()
            .find_map(|fact| match &fact.transition {
                StateTransition::Interpreter(InterpreterTransition::Create {
                    interpreter,
                    safety,
                }) => Some((
                    interpreter
                        .as_ref()
                        .and_then(TransitionSubject::literal)
                        .map(str::to_owned),
                    *safety,
                )),
                _ => None,
            })
    }

    /// tclsh 8.4, 8.5, 8.6, 9.0 and 9.1 agree on every row: the option scan
    /// continues past the path, `-safe` and `--` match by unique prefix,
    /// `--` takes the next word as the path whatever it spells, and a bad or
    /// ambiguous option or a second path is an error that creates nothing.
    #[test]
    fn create_reads_the_c_option_scan() {
        use ChildInterpreterSafety::{Inherited, Safe};
        crate::install_test_surface();
        let named = |path: &str, safety| Some((Some(path.to_owned()), safety));
        assert_eq!(created(&["x", "-safe"]), named("x", Safe));
        assert_eq!(created(&["-safe", "--", "z"]), named("z", Safe));
        assert_eq!(created(&["-s", "x"]), named("x", Safe));
        assert_eq!(created(&["--", "-safe"]), named("-safe", Inherited));
        assert_eq!(created(&["--", "--"]), named("--", Inherited));
        assert_eq!(created(&["-safe"]), Some((None, Safe)));
        assert_eq!(created(&[]), Some((None, Inherited)));
        for failing in [
            &["n", "-bogus"][..],
            &["-bogus", "x"],
            &["-"],
            &["a", "b"],
            &["--", "x", "-safe"],
            &["x", "--"],
        ] {
            assert_eq!(created(failing), None, "`interp create {failing:?}` fails");
        }
    }

    /// A computed word where an option could stand leaves the path unknown;
    /// it can only add safety, never take it away.
    #[test]
    fn create_abstains_on_a_computed_word_among_the_options() {
        crate::install_test_surface();
        let create = |words: &[InvocationWord<'_>]| {
            let arguments: Vec<InvocationWord<'_>> =
                std::iter::once(InvocationWord::Literal("create"))
                    .chain(words.iter().copied())
                    .collect();
            INTERP_CREATE_TRANSITIONS
                .resolve(InvocationArguments::structured(&arguments))
                .facts()
                .iter()
                .find_map(|fact| match &fact.transition {
                    StateTransition::Interpreter(InterpreterTransition::Create {
                        interpreter,
                        safety,
                    }) => Some((interpreter.clone(), *safety)),
                    _ => None,
                })
        };
        let unknown = |argument_index| {
            Some(TransitionSubject::Unknown {
                argument_index,
                word_kind: InvocationWordKind::Dynamic,
            })
        };
        assert_eq!(
            create(&[InvocationWord::Dynamic, InvocationWord::Literal("child")]),
            Some((unknown(1), ChildInterpreterSafety::Unknown))
        );
        assert_eq!(
            create(&[InvocationWord::Literal("-safe"), InvocationWord::Dynamic]),
            Some((unknown(2), ChildInterpreterSafety::Safe))
        );
        // After `--` a computed word is the path, and nothing else.
        assert_eq!(
            create(&[InvocationWord::Literal("--"), InvocationWord::Dynamic]),
            Some((unknown(2), ChildInterpreterSafety::Inherited))
        );
    }

    #[test]
    fn parent_command_projection_requires_one_actual_native_child_component() {
        crate::install_test_surface();
        for version in tcl_dialect::TclVersion::ALL {
            let dialect = tcl_native_model::InvocationDialect::for_version(version);
            for (path, command) in [
                ("sandbox", Some("sandbox")),
                ("{space name}", Some("space name")),
                ("a b", None),
                ("", None),
                ("{", None),
            ] {
                let transition = InterpreterTransition::Create {
                    interpreter: Some(TransitionSubject::Literal(path.to_owned())),
                    safety: ChildInterpreterSafety::Safe,
                };
                assert_eq!(
                    transition.created_parent_command(dialect).as_deref(),
                    command,
                    "{version:?}: {path}"
                );
            }
        }
        let transition = InterpreterTransition::Create {
            interpreter: Some(TransitionSubject::Literal("sandbox".to_owned())),
            safety: ChildInterpreterSafety::Safe,
        };
        for name in ["jim", "f5-irules"] {
            let owner = tcl_registry::model::ingress::static_context_for(name);
            let dialect = tcl_native_model::InvocationDialect::of_profile(
                owner
                    .commands()
                    .profile()
                    .expect("selected profile fixture"),
            );
            assert!(
                transition.created_parent_command(dialect).is_none(),
                "{name}"
            );
        }
    }

    #[test]
    fn delete_preserves_left_to_right_may_commit_transitions() {
        crate::install_test_surface();
        let transitions = INTERP_DELETE_TRANSITIONS.resolve(InvocationArguments::literals(&[
            "delete", "first", "missing",
        ]));

        assert_eq!(transitions.facts().len(), 2);
        assert!(
            transitions.facts().iter().all(|fact| {
                fact.commit == StateTransitionCommit::MayCommitBeforeAbruptCompletion
            })
        );
        assert!(matches!(
            &transitions.facts()[0].transition,
            StateTransition::Interpreter(InterpreterTransition::Delete {
                interpreter: TransitionSubject::LocatedLiteral { value: path, .. },
            }) if path == "first"
        ));
        assert!(matches!(
            &transitions.facts()[1].transition,
            StateTransition::Interpreter(InterpreterTransition::Delete {
                interpreter: TransitionSubject::LocatedLiteral { value: path, .. },
            }) if path == "missing"
        ));
    }

    #[test]
    fn dynamic_delete_path_keeps_its_typed_subject_and_widens_topology() {
        crate::install_test_surface();
        let words = [InvocationWord::Literal("delete"), InvocationWord::Dynamic];
        let transitions =
            INTERP_DELETE_TRANSITIONS.resolve(InvocationArguments::structured(&words));

        assert!(matches!(
            &transitions.facts()[0].transition,
            StateTransition::Interpreter(InterpreterTransition::Delete {
                interpreter: TransitionSubject::Unknown {
                    argument_index: 1,
                    word_kind: InvocationWordKind::Dynamic,
                },
            })
        ));
        assert!(transitions.facts().iter().any(|fact| matches!(
            &fact.transition,
            StateTransition::Widen(widening)
                if widening.domains.contains(&StateTransitionDomain::Interpreters)
        )));
    }

    #[test]
    fn dynamic_policy_operand_widens_only_the_policy_partition() {
        crate::install_test_surface();
        let words = [
            InvocationWord::Literal("recursionlimit"),
            InvocationWord::Dynamic,
            InvocationWord::Literal("42"),
        ];
        let transitions =
            INTERP_RECURSION_LIMIT_TRANSITIONS.resolve(InvocationArguments::structured(&words));
        let widening = transitions
            .facts()
            .iter()
            .find_map(|fact| match &fact.transition {
                StateTransition::Widen(widening) => Some(widening),
                _ => None,
            })
            .expect("dynamic interpreter path widens one declared partition");

        assert_eq!(
            widening.domains,
            vec![StateTransitionDomain::InterpreterPolicy]
        );
    }

    #[test]
    fn policy_queries_are_read_only_and_prefix_setters_do_not_reenter() {
        crate::install_test_surface();
        let recursion_query = INTERP_RECURSION_LIMIT_TRANSITIONS
            .resolve(InvocationArguments::literals(&["recursionlimit", "child"]));
        let recursion_set =
            INTERP_RECURSION_LIMIT_TRANSITIONS.resolve(InvocationArguments::literals(&[
                "recursionlimit",
                "child",
                "42",
            ]));
        let bgerror_query = INTERP_BGERROR_TRANSITIONS
            .resolve(InvocationArguments::literals(&["bgerror", "child"]));
        let bgerror_set = INTERP_BGERROR_TRANSITIONS.resolve(InvocationArguments::literals(&[
            "bgerror", "child", "handler",
        ]));

        assert_eq!(recursion_query.facts().len(), 0);
        assert_eq!(bgerror_query.facts().len(), 0);
        assert_eq!(recursion_set.facts().len(), 1);
        assert_eq!(bgerror_set.facts().len(), 1);

        let recursion_effect = INTERP_RECURSION_LIMIT_EFFECTS
            .resolve(InvocationArguments::literals(&["recursionlimit", "child"]));
        let bgerror_effect = INTERP_BGERROR_EFFECTS.resolve(InvocationArguments::literals(&[
            "bgerror", "child", "handler",
        ]));
        assert!(recursion_effect.accesses().iter().any(|access| {
            access.domain == WorldStateDomain::InterpreterPolicy
                && access.mode == EffectAccessMode::Read
        }));
        assert!(bgerror_effect.accesses().iter().any(|access| {
            access.domain == WorldStateDomain::InterpreterPolicy
                && access.mode == EffectAccessMode::ReadWrite
        }));
        assert_eq!(bgerror_effect.callback(), CallbackEffect::NONE);
    }

    #[test]
    fn alias_normal_binding_contract_does_not_license_interp_script_execution() {
        crate::install_test_surface();
        let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
        let registry = CommandRegistry::build_default().project_for_profile(profile);
        let dialect = tcl_native_model::InvocationDialect::of_profile(profile);
        let irules = tcl_dialect::DialectProfile::irules();
        let irules_registry = CommandRegistry::build_default().project_for_profile(irules);
        assert!(
            irules_registry
                .resolve_structured_invocation(
                    InvocationWords::literals("interp", &["alias", "", "parts", "", "split"])
                        .with_dialect(tcl_native_model::InvocationDialect::of_profile(irules)),
                    irules_registry.own_surface_query(),
                )
                .resolved()
                .is_none(),
            "the contract does not add a missing host command"
        );
        for (args, expected) in [
            (vec!["alias", "", "parts", "", "split"], true),
            (vec!["alias", "", "parts"], true),
            (vec!["eval", "", "puts YES"], false),
            (vec!["delete", "child"], false),
        ] {
            let words = InvocationWords::literals("interp", &args).with_dialect(dialect);
            let invocation =
                registry.resolve_structured_invocation(words, registry.own_surface_query());
            let facts = invocation
                .resolved()
                .expect("authored interp member")
                .facts();
            assert_eq!(
                facts
                    .successful_handler_effects(
                        words.arguments(),
                        tcl_registry::VariableAliasFrame::Global
                    )
                    .is_some(),
                expected,
                "{args:?}"
            );
            if expected {
                assert_eq!(
                    facts.successful_handler,
                    Some(
                        tcl_registry::native_compilation::SuccessfulHandlerSpec::CommandBindingTransition
                    )
                );
                assert_eq!(
                    facts.native_compilation.unwrap().select_for_facts(
                        words,
                        &vec![
                            tcl_registry::native_compilation::NativeCompilationWordShape::Literal;
                            args.len()
                        ],
                        &facts,
                        Some(dialect),
                        tcl_registry::native_compilation::NativeCompilationContext {
                            mode: tcl_registry::native_compilation::NativeCompilationMode::BytecodeObject,
                            frame: tcl_registry::native_compilation::NativeCompilationFrame::ProcedureCode,
                            loop_depth: 0,
                            catch_depth: Some(0)
                        }
                    ),
                    tcl_registry::native_compilation::NativeCompilationSelection::Generic
                );
            }
        }
    }

    #[test]
    fn original_alias_effects_separate_policy_reads_from_binding_lifecycle() {
        crate::install_test_surface();
        // Implementation contract: naming.alias.original-fresh-creation-transfer
        // docs/design/analysis/name-resolution-proofs/original-fresh-alias-creation-transfer.md
        for version in tcl_dialect::TclVersion::ALL {
            let profile =
                tcl_dialect::DialectProfile::find(version.dialect_profile_name()).unwrap();
            let registry = CommandRegistry::build_default().project_for_profile(profile);
            let dialect = tcl_native_model::InvocationDialect::of_profile(profile);
            for (arguments, mutation) in [
                (vec!["alias", "", "forward", "", "future", "HELD"], true),
                (vec!["alias", "", "forward", ""], true),
                (vec!["alias", "", "forward"], false),
            ] {
                let invocation = registry.resolve_structured_invocation(
                    InvocationWords::literals("interp", &arguments).with_dialect(dialect),
                    registry.own_surface_query(),
                );
                let facts = invocation.resolved().unwrap().facts();
                let effects = facts.world_state_effects();
                assert!(effects.accesses().iter().any(|access| {
                    access.domain == WorldStateDomain::InterpreterPolicy
                        && access.mode == EffectAccessMode::Read
                }));
                assert!(effects.accesses().iter().all(|access| {
                    access.domain != WorldStateDomain::InterpreterPolicy
                        || access.mode == EffectAccessMode::Read
                }));
                let transitions = facts.state_transitions.declared().unwrap();
                assert_eq!(!transitions.facts().is_empty(), mutation);
                if mutation {
                    assert!(transitions.facts().iter().all(|fact| {
                        matches!(fact.transition, StateTransition::CommandBinding(_))
                            && fact.commit == StateTransitionCommit::MayCommitBeforeAbruptCompletion
                    }));
                    assert!(
                        effects
                            .callback()
                            .kinds
                            .contains(tcl_registry::world_effect::CallbackKinds::TRACE)
                    );
                }
            }
            let invocation = registry.resolve_structured_invocation(
                InvocationWords::literals("interp", &["create", "child"]).with_dialect(dialect),
                registry.own_surface_query(),
            );
            assert!(
                invocation
                    .resolved()
                    .unwrap()
                    .facts()
                    .state_transitions
                    .declared()
                    .unwrap()
                    .facts()
                    .iter()
                    .any(|fact| { matches!(fact.transition, StateTransition::Interpreter(_)) })
            );
        }
    }

    #[test]
    fn policy_setter_uses_the_transition_write_only_on_completion() {
        crate::install_test_surface();
        let registry = CommandRegistry::build_default();
        let invocation = registry.resolve_structured_invocation(
            InvocationWords::literals("interp", &["recursionlimit", "child", "42"]),
            Some(SurfaceQuery::core(Family::Tcl, "9.0")),
        );
        let facts = invocation
            .resolved()
            .expect("interp recursionlimit resolves in Tcl 9")
            .facts();

        assert!(facts.world_state_effects().accesses().iter().any(|access| {
            access.domain == WorldStateDomain::InterpreterPolicy
                && access.mode == EffectAccessMode::Read
        }));
        assert!(facts.world_state_effects().accesses().iter().all(|access| {
            access.domain != WorldStateDomain::InterpreterPolicy
                || access.mode != EffectAccessMode::ReadWrite
        }));
    }

    #[test]
    fn hide_and_expose_default_the_destination_name() {
        crate::install_test_surface();
        let hidden = INTERP_HIDE_TRANSITIONS
            .resolve(InvocationArguments::literals(&["hide", "child", "puts"]));
        let exposed = INTERP_EXPOSE_TRANSITIONS
            .resolve(InvocationArguments::literals(&["expose", "child", "puts"]));

        assert!(matches!(
            &hidden.facts()[0].transition,
            StateTransition::Interpreter(InterpreterTransition::Hide {
                visible: TransitionSubject::LocatedLiteral { value: visible, .. },
                hidden: TransitionSubject::LocatedLiteral { value: hidden, .. },
                ..
            }) if visible == "puts" && hidden == "puts"
        ));
        assert!(matches!(
            &exposed.facts()[0].transition,
            StateTransition::Interpreter(InterpreterTransition::Expose {
                hidden: TransitionSubject::LocatedLiteral { value: hidden, .. },
                visible: TransitionSubject::LocatedLiteral { value: visible, .. },
                ..
            }) if hidden == "puts" && visible == "puts"
        ));
    }

    #[test]
    fn legacy_slaves_and_alias_target_keep_their_tcl9_surface() {
        crate::install_test_surface();
        let spec = super::spec();
        let slaves = spec
            .resolve_subcommand_for_dialect("slaves", Some(SurfaceQuery::core(Family::Tcl, "9.0")))
            .expect("Tcl 9 accepts the legacy interp slaves spelling");
        assert_eq!(slaves.return_type, Some(TclType::List));

        let target = spec.subcommand("target").expect("interp target spec");
        // `interp target` returns either `{}` or `{targetPath targetCmd}`.
        assert_eq!(target.return_type, Some(TclType::List));
    }
}

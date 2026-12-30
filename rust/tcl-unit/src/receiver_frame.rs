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

//! When a receiver-selected (`TclOO`) method body's relative command heads
//! provably resolve as they would in the global namespace (#2607).
//!
//! A `TclOO` method runs with its object's private namespace current
//! (`::oo::ObjN`, or the namespace `createWithNamespace` named), whose
//! command path is `::oo::Helpers` and then `::`. A relative head such as
//! `set` therefore resolves to `::oo::ObjN::set`, then
//! `::oo::Helpers::set`, then `::set`. Lowering cannot name the object, so
//! [`tcl_binding::ir_helpers::requires_runtime_command_namespace`] marks such a
//! body and the compilation unit builds it as a complexity-guarded unit:
//! no SSA lattices, so W210 and the rest of the dataflow family stay silent
//! on every method that calls an unqualified command — nearly all of them.
//!
//! Nothing about a method body itself makes the shadow possible; something
//! must *create* a command in a namespace an object can select or search.
//! [`ReceiverFrameProof`] proves no static path to one exists in the module
//! and admits the body to the ordinary deep pipeline only then. The rule,
//! every clause of which must hold:
//!
//! 1. **No command created out of sight of clause 4.** Clause 4 sees every
//!    definition whose subject it can name; this clause refuses the ways a
//!    command reaches an object's namespace or `::oo::Helpers` unnamed:
//!    a `proc` / `rename` / `interp alias` / delete whose subject is computed
//!    ([`ModuleCommandMutations::nameable_rebound_builtins`]); any
//!    command-binding or namespace effect written in a receiver- or
//!    caller-selected frame (a method body, the body of `uplevel 1` or of a
//!    `namespace eval` of a computed namespace), where a relative subject
//!    lands in a namespace this scan cannot spell; a script computed at run
//!    time anywhere (`eval $s`, `uplevel 1 $s`, a callback built from
//!    substitutions), which may spell such a definition; and an `uplevel` to
//!    a caller's frame that analysis lowering did not inline.
//!
//!    Deliberately *not* refused, because a plain procedure's unqualified
//!    heads carry exactly the same risk and its body is analysed regardless:
//!    `package require`, `source`, an unresolved command head and a
//!    redefined procedure. Code the module cannot see may define
//!    `::oo::Helpers::string` as readily as `::string`; neither is a
//!    method-specific hazard, and refusing on them silenced W210 in every
//!    method of every file that loads a package. A redefined procedure's
//!    earlier body is not retained, so a caller-frame definition in it is
//!    invisible here, exactly as its caller-frame writes are to the
//!    procedure family.
//! 2. **No namespace resolution or `expr` function change.** No command in a
//!    `tcl::mathfunc` namespace is defined or replaced: `expr` runs one with
//!    no head that clause 4 sees. No `namespace path`, `import`, `forget`,
//!    `unknown`, `ensemble` or namespace delete anywhere: any of them could
//!    add a namespace an object searches, or import into one.
//! 3. **No script run in an object namespace.** No word anywhere in the
//!    module names a built-in object method that evaluates a script in the
//!    receiver's namespace ([`ObjectSystemProfile::receiver_namespace_script_methods`]:
//!    `my eval`, `$obj eval` after `export eval`, `forward e my eval`), except
//!    as a registry subcommand word of the call's own head (`namespace eval`).
//! 4. **Every relative head is unshadowed by name.** Each relative literal
//!    head the body names (nested bodies and command substitutions included)
//!    is a bare name (no `::`), is not distrusted as a builtin
//!    ([`ModuleCommandMutations::observed_binding_is_the_builtin`]: no
//!    qualified `proc ::ns::set`, no rename or alias onto it, no import into
//!    an opaque namespace), and no procedure, class, `rename` or
//!    `interp alias` target outside `::` carries the same tail.
//!
//! Known gaps, shared with the module-wide command-trust gate (#2164): a
//! command or method name computed at run time (`$p ::ns::set …` with
//! `p = proc`, `my $m {…}` with `m = eval`) is not treated as a definition;
//! a definition inside a command substitution in a selected frame is seen
//! only when its head is registry-declared to define a procedure or run
//! code; and a command created in another file, a package, or a namespace a
//! script outside this module selects is invisible to a single-file proof,
//! exactly as it is for a procedure in a named namespace.
//!
//! [`ObjectSystemProfile::receiver_namespace_script_methods`]: tcl_registry::definer::object_system_profile::ObjectSystemProfile::receiver_namespace_script_methods

use std::collections::HashSet;

use tcl_binding::command_binding::ModuleCommandMutations;
use tcl_binding::command_binding::ir::{
    ExecutionNamespace, MethodDef, Module, ReceiverScripts, Script, Statement,
};
use tcl_binding::command_binding::ir_facts::GlobalCommandBody;
use tcl_binding::ir_helpers::CommandWord;
use tcl_registry::definer::TCLOO_PROFILE;
use tcl_registry::facts::FactView;
use tcl_registry::frame_effect::FrameArgLayout;
use tcl_registry::mathfunc::is_math_function_command;
use tcl_registry::{ArgRole, Traits};
use tcl_syntax::naming::{is_absolute, is_qualified, key_holder_and_tail};

/// The module-wide half of the #2607 rule, computed once per compilation
/// unit; [`Self::admits`] adds the per-body half.
pub(crate) struct ReceiverFrameProof<'a> {
    module: &'a Module,
    registry: FactView<'a>,
    trust: &'a ModuleCommandMutations,
    known_classes: &'a HashSet<String>,
    module_closed: bool,
}

/// The method as its global-command body runs it: its own parameters and
/// object state, and no entry state of one particular object.
pub(crate) fn with_global_commands(method: &MethodDef, body: &GlobalCommandBody) -> MethodDef {
    let mut method = method.clone();
    method.body = body.script.clone();
    // The body ran as a procedure of its own, never as an activation of the
    // method, so the method's parameters and object state are its entry facts.
    method.body.executed_source = None;
    method.instance_vars.clone_from(&body.instance_vars);
    method.facts = tcl_binding::command_binding::ir_facts::MethodFacts::default();
    method
}

impl<'a> ReceiverFrameProof<'a> {
    /// Evaluate clauses 1–3 of the module rule.
    pub(crate) fn new(
        module: &'a Module,
        registry: FactView<'a>,
        trust: &'a ModuleCommandMutations,
        known_classes: &'a HashSet<String>,
    ) -> Self {
        let module_closed = trust.nameable_rebound_builtins().is_some()
            && !trust.changes_command_resolution()
            && !defines_math_functions(module, trust)
            && !module.oo_evidence.unretained_executable_roots
            && !module.oo_evidence.dynamic_target
            && module.oo_evidence.receiver_scripts == ReceiverScripts::NotNamed
            && !module_reaches_receiver_namespace_script(module, registry)
            && !module_defines_commands_out_of_sight(module, registry);
        Self {
            module,
            registry,
            trust,
            known_classes,
            module_closed,
        }
    }

    /// Whether `body`, run in a receiver-selected namespace, resolves every
    /// relative command head exactly as the global namespace does.
    pub(crate) fn admits(&self, body: &Script) -> bool {
        self.module_closed
            && !tcl_binding::ir_helpers::any_command_head_in_receiver(
                body,
                self.registry,
                |head, receiver_selected| {
                    if receiver_selected {
                        !self.head_resolves_globally(head)
                    } else {
                        !self.trust.observed_binding_is_the_builtin(head)
                    }
                },
            )
    }

    /// Clause 4 for one relative head.
    fn head_resolves_globally(&self, head: &str) -> bool {
        if head.is_empty() || is_qualified(head.as_bytes()) {
            return false;
        }
        if !self.trust.observed_binding_is_the_builtin(head)
            || self.trust.defines_tail_outside_global(self.module, head)
        {
            return false;
        }
        let shadows = |class: &String| {
            let (holder, tail) = key_holder_and_tail(class);
            tail == head && holder != "::"
        };
        !self.known_classes.iter().any(shadows)
    }
}

/// Whether the module may change what an `expr` function runs. A function is
/// no command head of the body that calls it, so clause 4 never sees it, and
/// the procedure behind it can reach the body's frame with `uplevel`.
fn defines_math_functions(module: &Module, trust: &ModuleCommandMutations) -> bool {
    trust.rebinds_math_functions()
        || module
            .procedures
            .values()
            .any(|procedure| is_math_function_command(&procedure.qualified_name))
}

/// Clause 3 over every executable IR root: a call word naming a
/// receiver-namespace script method anywhere but as its own head's registry
/// subcommand word.
fn module_reaches_receiver_namespace_script(module: &Module, registry: FactView<'_>) -> bool {
    let methods = TCLOO_PROFILE.receiver_namespace_script_methods();
    let mut pending: Vec<&Script> = module
        .executable_script_roots()
        .into_iter()
        .map(|(script, _)| script)
        .collect();
    let mut depth_budget = 1usize << 20;
    while let Some(script) = pending.pop() {
        for stmt in &script.statements {
            depth_budget = depth_budget.saturating_sub(1);
            if depth_budget == 0 || statement_names_method(stmt, registry, methods) {
                return true;
            }
            pending.extend(tcl_binding::ir_helpers::nested_bodies(stmt));
        }
    }
    false
}

/// Whether one statement (or a command substituted into it) names one of
/// `methods` outside its head's registry subcommand position.
fn statement_names_method(stmt: &Statement, registry: FactView<'_>, methods: &[&str]) -> bool {
    if let Statement::Call { command, args, .. } | Statement::Barrier { command, args, .. } = stmt
        && words_name_method(
            command,
            args.iter().map(|arg| Some(arg.as_str())),
            registry,
            methods,
        )
    {
        return true;
    }
    let embedded = tcl_binding::ir_helpers::evaluated_command_substitutions(stmt, registry);
    embedded.commands.iter().any(|words| {
        let Some((head, rest)) = words.split_first() else {
            return false;
        };
        let head = head.literal().unwrap_or_default();
        words_name_method(
            head,
            rest.iter().map(CommandWord::literal),
            registry,
            methods,
        )
    })
}

fn words_name_method<'w>(
    head: &str,
    args: impl Iterator<Item = Option<&'w str>>,
    registry: FactView<'_>,
    methods: &[&str],
) -> bool {
    let spec = registry.get(head);
    args.enumerate().any(|(index, word)| {
        word.is_some_and(|word| {
            methods.contains(&word)
                && !(index == 0 && spec.is_some_and(|spec| spec.subcommand(word).is_some()))
        })
    })
}

/// Clause 1 over every executable IR root: whether some body creates a
/// command where clause 4's name check cannot see it — a binding effect in a
/// receiver- or caller-selected frame, a script computed at run time, or a
/// caller-frame `uplevel` left unlowered.
///
/// `selected` follows the frame a body runs in: a runtime-selected root, and
/// everything an `uplevel` lowered with a non-zero shift (relative, or
/// absolute past the global frame) runs. An inline `eval` body inherits its
/// host's frame. Exhausting the walk budget answers `true`.
fn module_defines_commands_out_of_sight(module: &Module, registry: FactView<'_>) -> bool {
    let mut pending: Vec<(&Script, bool)> = module
        .executable_script_roots()
        .into_iter()
        .map(|(script, namespace)| {
            (
                script,
                matches!(namespace, ExecutionNamespace::RuntimeSelected),
            )
        })
        .collect();
    let mut budget = 1usize << 20;
    while let Some((script, selected)) = pending.pop() {
        for stmt in &script.statements {
            budget = budget.saturating_sub(1);
            if budget == 0 || statement_defines_out_of_sight(stmt, selected, registry) {
                return true;
            }
            let inner = selected || upframe_selects_another_frame(stmt);
            pending.extend(
                tcl_binding::ir_helpers::nested_bodies(stmt)
                    .into_iter()
                    .map(|body| (body, inner)),
            );
        }
    }
    false
}

/// Whether a lowered `uplevel` body runs in a frame other than the current
/// one or the global one.
const fn upframe_selects_another_frame(stmt: &Statement) -> bool {
    matches!(stmt, Statement::UpFrame { frame_shift, .. } if *frame_shift != 0)
}

/// The single-statement half of [`module_defines_commands_out_of_sight`],
/// command substitutions included.
fn statement_defines_out_of_sight(
    stmt: &Statement,
    selected: bool,
    registry: FactView<'_>,
) -> bool {
    if selected && tcl_binding::native::statement_declares_command_binding_effect(stmt, registry) {
        return true;
    }
    if let Statement::Call {
        command,
        args,
        tokens,
        ..
    }
    | Statement::Barrier {
        command,
        args,
        tokens,
        ..
    } = stmt
    {
        let words: Vec<ScriptWord<'_>> = args
            .iter()
            .enumerate()
            .map(|(index, text)| ScriptWord {
                text,
                substituted: tokens.as_ref().is_some_and(|tokens| {
                    tokens
                        .expand_word
                        .as_ref()
                        .is_some_and(|flags| flags.get(index + 1) == Some(&true))
                }) || (!tokens
                    .as_ref()
                    .is_some_and(|tokens| tokens.arg_is_braced_literal(index))
                    && (text.contains('$') || text.contains('['))),
            })
            .collect();
        if command_runs_unseen_script(command, &words, registry)
            || runs_script_in_unnamed_namespace(command, &words, selected, registry)
        {
            return true;
        }
    }
    let embedded = tcl_binding::ir_helpers::evaluated_command_substitutions(stmt, registry);
    embedded.opaque
        || embedded.all_commands().any(|words| {
            let Some((head, rest)) = words.split_first() else {
                return false;
            };
            let Some(head) = head.literal() else {
                return false;
            };
            let rest: Vec<ScriptWord<'_>> = rest
                .iter()
                .map(|word| ScriptWord {
                    text: &word.text,
                    substituted: word.substituted || word.expanded,
                })
                .collect();
            command_runs_unseen_script(head, &rest, registry)
                || (selected
                    && registry.get(head).is_some_and(|spec| {
                        spec.traits.contains(Traits::DEFINES_PROCEDURE)
                            || spec.traits.contains(Traits::EVALUATES_CODE)
                    }))
        })
}

/// Whether `command args…` runs a script with a namespace current that this
/// scan cannot name — `namespace inscope [namespace current] {…}` in a method
/// runs in the object's namespace — so a relative definition in the script
/// lands where clause 4 cannot look. The namespace word is the registry's
/// [`ArgRole::NamespaceName`]; it is unnamed when substituted, or relative
/// in a selected frame.
fn runs_script_in_unnamed_namespace(
    command: &str,
    words: &[ScriptWord<'_>],
    selected: bool,
    registry: FactView<'_>,
) -> bool {
    let texts: Vec<&str> = words.iter().map(|word| word.text).collect();
    let unnamed = registry
        .arg_indices_for_role(command, &texts, ArgRole::NamespaceName)
        .into_iter()
        .filter_map(|index| words.get(index))
        .any(|word| word.substituted || (selected && !is_absolute(word.text)));
    unnamed
        && (0..words.len()).any(|index| {
            registry
                .script_timing(command, &texts, index, registry.own_surface_query())
                .is_some()
        })
}

/// One argument word as [`command_runs_unseen_script`] reads it.
struct ScriptWord<'a> {
    text: &'a str,
    /// The word's value is not its source text (`$`, `[…]`, `{*}`).
    substituted: bool,
}

/// Whether `command args…` runs a script this analysis cannot read — some
/// script word (the registry's executable positions, every word after the
/// first of them when the command concatenates its script words) is
/// substituted — or runs a script in a caller's frame without analysis
/// lowering having inlined it.
fn command_runs_unseen_script(
    command: &str,
    words: &[ScriptWord<'_>],
    registry: FactView<'_>,
) -> bool {
    let Some(spec) = registry.get(command) else {
        return false;
    };
    let texts: Vec<&str> = words.iter().map(|word| word.text).collect();
    if let Some(frame) = spec.frame_effect
        && frame.layout == FrameArgLayout::ScriptInSelectedFrame
    {
        let (level, _) = frame.resolve_in(&texts, registry);
        if !level.is_current_frame() && !level.is_global_frame() {
            return true;
        }
    }
    if !words.iter().any(|word| word.substituted) {
        return false;
    }
    let surface = registry.own_surface_query();
    let mut scripts = (0..words.len()).filter(|&index| {
        registry
            .script_timing(command, &texts, index, surface)
            .is_some()
    });
    let Some(first) = scripts.next() else {
        return false;
    };
    if spec.traits.contains(Traits::SCRIPT_CONCATENATES_ARGS) {
        return words[first..].iter().any(|word| word.substituted);
    }
    std::iter::once(first)
        .chain(scripts)
        .any(|index| words[index].substituted)
}

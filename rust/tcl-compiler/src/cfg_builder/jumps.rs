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

//! The loop jumps a statement may make besides a plain `break` or `continue`.
//!
//! A command that completes with `TCL_BREAK` or `TCL_CONTINUE` ends the pass
//! of the loop around it wherever it runs: in a substitution (`set r
//! [break]`), in a condition, in a script a substitution runs (`[if $c
//! {break}]`), under another name, or in a procedure that does `return -code
//! break`. An analysis build gives such a statement an edge to the loop's
//! target from the state before it and from the state after it.

use std::collections::{BTreeSet, HashMap};

use tcl_registry::completion::CompletionCode;
use tcl_registry::frame_effect::FrameArgLayout;
use tcl_registry::hooks::LoweringHookId;
use tcl_registry::value_transfer::completion::ReturnDecoding;
use tcl_registry::{ArgRole, CommandRegistry, InvocationArguments, Traits};

use super::global_write_info::BodySubstitutions;
use super::upvar_info::UpvarInfo;
use super::{CfgBuilder, CfgCommandClasses, ModuleCommandBindings, Script, Span, Statement};
use crate::ir_helpers::CommandWord;
use crate::signature_scan::arity::is_variadic_formal_name;

/// Which jumps of the loop around it a command may make.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct LoopJumps {
    /// It may complete with `TCL_BREAK`.
    pub breaks: bool,
    /// It may complete with `TCL_CONTINUE`.
    pub continues: bool,
}

impl LoopJumps {
    /// Both jumps.
    pub const EITHER: Self = Self {
        breaks: true,
        continues: true,
    };

    /// Whether the command may jump at all.
    #[must_use]
    pub const fn any(self) -> bool {
        self.breaks || self.continues
    }

    /// Add the jumps of `other`.
    pub fn add(&mut self, other: Self) {
        self.breaks |= other.breaks;
        self.continues |= other.continues;
    }

    fn of_code(code: CompletionCode) -> Self {
        Self {
            breaks: code == CompletionCode::Break,
            continues: code == CompletionCode::Continue,
        }
    }
}

/// What a procedure's own body says of the jumps a call to it may make.
#[derive(Debug, Clone, Default)]
pub(super) struct ProcedureJumps {
    pub(super) own: LoopJumps,
    /// Those it makes further out than its own call (`return -level 2 -code
    /// break`).
    pub(super) beyond: LoopJumps,
    /// The procedures it leaves for by `tailcall`, whose completion is its own.
    pub(super) tail_calls: BTreeSet<String>,
    pub(super) script_params: ScriptParams,
}

/// Which parameters of a procedure it runs as a script (`uplevel 1 $body`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct ScriptParams {
    /// Their positions.
    at: BTreeSet<usize>,
    /// The position of a trailing `args` it runs.
    rest: Option<usize>,
}

impl ScriptParams {
    pub(super) fn is_empty(&self) -> bool {
        self.at.is_empty() && self.rest.is_none()
    }

    /// Whether `args` gives one of them a text that is not known.
    fn takes_computed(&self, args: InvocationArguments<'_>) -> bool {
        if self.is_empty() || args.are_all_literals() {
            return false;
        }
        !args.has_exact_argv_len()
            || (0..args.len()).any(|index| {
                args.literal_at(index).is_none()
                    && (self.at.contains(&index) || self.rest.is_some_and(|rest| rest <= index))
            })
    }
}

/// The loop jumps of a module's commands that a call does not name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct ModuleJumps {
    /// Those of any of its methods.
    methods: LoopJumps,
    /// Those of any of its procedures.
    procedures: LoopJumps,
    /// The commands with an execution trace, whose handler's jump is the
    /// command's.
    traced: BTreeSet<String>,
    /// An execution trace is set on a command whose name is computed.
    any_traced: bool,
}

impl ModuleJumps {
    pub(super) fn of(
        module: &crate::ir::Module,
        registry: &CommandRegistry,
        bindings: &ModuleCommandBindings,
        procedures: &HashMap<String, UpvarInfo>,
    ) -> Self {
        let mut any = LoopJumps::default();
        for info in procedures.values() {
            any.add(info.loop_jumps);
        }
        Self {
            methods: method_jumps(module, registry, bindings, procedures),
            procedures: any,
            traced: module
                .traced_commands
                .iter()
                .map(|name| name.trim_start_matches(':').to_owned())
                .collect(),
            any_traced: module.has_dynamic_trace,
        }
    }

    /// The jumps the handler of an execution trace on `command` may make.
    fn of_trace(&self, command: &str) -> LoopJumps {
        if self.any_traced || self.traced.contains(command.trim_start_matches(':')) {
            self.procedures
        } else {
            LoopJumps::default()
        }
    }
}

impl CfgCommandClasses {
    /// The jumps a command whose name is computed makes if it is a `return`
    /// counting `level` frames out, or where it stands a `break`: with no
    /// words, or with those of a `return` that names its code.
    fn unnamed_jumps(&self, args: InvocationArguments<'_>, level: u32) -> LoopJumps {
        if args.is_empty() {
            return if level == 0 {
                LoopJumps::EITHER
            } else {
                LoopJumps::default()
            };
        }
        match self.decode_return(args) {
            ReturnDecoding::Completes(completion) if completion.level == level => {
                LoopJumps::of_code(completion.code)
            }
            ReturnDecoding::Unknown(_)
                if (0..args.len()).any(|at| {
                    args.literal_at(at)
                        // registry-axis-ok: irreducible — the command's name is computed, so no spec says what its words are, and these two give a `return` its code; until never
                        .is_some_and(|word| matches!(word, "-code" | "-options"))
                }) =>
            {
                LoopJumps::EITHER
            }
            _ => LoopJumps::default(),
        }
    }

    /// Whether `command` runs, as part of this call, a script that is not
    /// known text and whose jumps leave it: `eval $script`, but no loop body,
    /// and not the script of a `catch`.
    fn runs_computed_script(
        &self,
        command: &str,
        args: InvocationArguments<'_>,
        registry: &CommandRegistry,
    ) -> bool {
        let takes_jumps = self
            .semantics
            .command(command.trim_start_matches(':'))
            .is_none_or(|facts| {
                facts.has_traits(Traits::HAS_LOOP_BODY)
                    || facts.lowering_hook() == Some(LoweringHookId::Catch)
            });
        if takes_jumps || args.are_all_literals() {
            return false;
        }
        let texts: Vec<&str> = (0..args.len())
            .map(|index| args.literal_at(index).unwrap_or_default())
            .collect();
        let surface = registry.own_surface_query();
        registry
            .plain_body_arg_indices(command, &texts)
            .into_iter()
            .any(|index| {
                args.literal_at(index).is_none()
                    && registry
                        .script_timing(command, &texts, index, surface)
                        .is_none_or(|timing| timing == tcl_registry::ScriptTiming::SameInvocation)
            })
    }

    /// The jumps the registry command `command` makes when it completes, from
    /// a `return` counting `level` frames out: 0 where it stands, 1 for the
    /// call of the procedure that runs it.
    fn completion_jumps(
        &self,
        command: &str,
        args: InvocationArguments<'_>,
        level: u32,
    ) -> LoopJumps {
        let Some(facts) = self.semantics.command(command.trim_start_matches(':')) else {
            return LoopJumps::default();
        };
        if facts.lowering_hook() == Some(LoweringHookId::Return) {
            return match self.decode_return(args) {
                ReturnDecoding::Completes(completion) if level == completion.level => {
                    LoopJumps::of_code(completion.code)
                }
                ReturnDecoding::Completes(_) | ReturnDecoding::Rejects => LoopJumps::default(),
                ReturnDecoding::Unknown(_) => LoopJumps::EITHER,
            };
        }
        // `break` in a procedure's own body, outside a loop, is an error.
        LoopJumps {
            breaks: level == 0 && facts.has_traits(Traits::BREAKS_LOOP),
            continues: level == 0 && facts.has_traits(Traits::CONTINUES_LOOP),
        }
    }

    /// How many calls are around the command that `command`, run inside
    /// `calls` calls, leaves the innermost of them for: `None` unless it is a
    /// `tailcall` in one of those calls.
    fn tailcall_depth(&self, command: &str, calls: u32) -> Option<u32> {
        self.is_tailcall_command(command)
            .then(|| calls.checked_sub(1))
            .flatten()
    }

    /// The jumps a `return` makes further out than `level` calls.
    fn outer_completion_jumps(
        &self,
        command: &str,
        args: InvocationArguments<'_>,
        level: u32,
    ) -> LoopJumps {
        let returns = self
            .semantics
            .command(command.trim_start_matches(':'))
            .is_some_and(|facts| facts.lowering_hook() == Some(LoweringHookId::Return));
        match returns.then(|| self.decode_return(args)) {
            Some(ReturnDecoding::Completes(completion)) if completion.level > level => {
                LoopJumps::of_code(completion.code)
            }
            _ => LoopJumps::default(),
        }
    }
}

/// Nesting at which a script inside a script counts as one that may jump.
const MAX_SCRIPT_DEPTH: u32 = 16;

/// A script a command runs outside the frame it stands in, whose completion
/// is the command's own.
struct OtherFrameScript {
    /// Its text, where that is known.
    text: Option<String>,
    /// How many calls it adds: 1 for the body of a lambda, whose `return`
    /// completes the lambda.
    calls: u32,
    /// The namespace it runs in, as written, where the command names one.
    namespace: Option<String>,
}

/// The scripts the registry command `command` runs, as part of the call, in a
/// frame other than the one it stands in: that of `uplevel`, `namespace eval`
/// or `apply`.
fn other_frame_scripts(
    command: &str,
    args: InvocationArguments<'_>,
    registry: &CommandRegistry,
) -> Vec<OtherFrameScript> {
    let words: Vec<Option<&str>> = (0..args.len()).map(|at| args.literal_at(at)).collect();
    let texts: Vec<&str> = words.iter().map(|word| word.unwrap_or_default()).collect();
    if registry
        .frame_effect(command)
        .is_some_and(|effect| effect.layout == FrameArgLayout::ScriptInSelectedFrame)
    {
        let text = args.are_all_literals().then(|| {
            let effect = registry.frame_effect(command).expect("checked above");
            effect.resolve_in(&texts, registry).1.join(" ")
        });
        return vec![OtherFrameScript {
            text,
            calls: 0,
            namespace: None,
        }];
    }
    let mut scripts = Vec::new();
    for index in registry.arg_indices_for_role(command, &texts, ArgRole::LambdaLiteral) {
        let lambda = words.get(index).copied().flatten().and_then(|lambda| {
            tcl_syntax::word_rules::WordValueRules::of_profile(registry.profile())
                .split_list(lambda)
                .ok()
        });
        let part = |at: usize| Some(lambda.as_ref()?.get(at)?.to_string());
        scripts.push(OtherFrameScript {
            text: part(1),
            calls: 1,
            namespace: Some(format!("::{}", part(2).unwrap_or_default())),
        });
    }
    let own = registry.plain_body_arg_indices(command, &texts);
    let surface = registry.own_surface_query();
    let bodies = registry.arg_indices_for_role(command, &texts, ArgRole::Body);
    let namespace = registry
        .arg_indices_for_role(command, &texts, ArgRole::NamespaceName)
        .into_iter()
        .find_map(|index| words.get(index).copied().flatten())
        .map(str::to_owned);
    scripts.extend(
        bodies
            .into_iter()
            .filter(|index| !own.contains(index))
            .filter(|index| {
                registry.script_timing(command, &texts, *index, surface)
                    == Some(tcl_registry::ScriptTiming::SameInvocation)
            })
            .map(|index| OtherFrameScript {
                text: words.get(index).copied().flatten().map(str::to_owned),
                calls: 0,
                namespace: namespace.clone(),
            }),
    );
    scripts
}

/// The commands `command` joins from its words and runs in the frame it stands
/// in, where it names the first itself and not every argument is known (`eval
/// return $args`).
fn begun_commands(
    command: &str,
    args: InvocationArguments<'_>,
    registry: &CommandRegistry,
) -> Vec<Vec<CommandWord>> {
    let joins = registry
        .frame_effect(command.trim_start_matches(':'))
        .is_some_and(|effect| effect.layout == FrameArgLayout::ScriptInCurrentFrame);
    if !joins || args.are_all_literals() || args.literal_at(0).is_none() {
        return Vec::new();
    }
    let words: Vec<&str> = (0..args.len())
        .map(|at| args.literal_at(at).unwrap_or("$_"))
        .collect();
    let commands = crate::ir_helpers::commands_of_script(&words.join(" "), registry, None);
    commands
        .all_commands()
        .map(|words| {
            let mut words = words.clone();
            for word in &mut words {
                word.expanded |= word.literal().is_none();
            }
            words
        })
        .collect()
}

/// The scripts `target` runs in the frame it stands in (`eval`, `if`), where
/// their text is known and a jump leaves them.
fn own_frame_scripts(
    target: &crate::command_binding::ResolvedCommandTarget,
    args: InvocationArguments<'_>,
    registry: &CommandRegistry,
) -> Vec<String> {
    let command = target.command.trim_start_matches(':');
    let takes_jumps = registry.get(command).is_none_or(|spec| {
        spec.traits.contains(Traits::HAS_LOOP_BODY)
            || spec.lowering_hook == Some(LoweringHookId::Catch)
    });
    if !target.registry_backed || takes_jumps {
        return Vec::new();
    }
    let texts: Vec<&str> = (0..args.len())
        .map(|at| args.literal_at(at).unwrap_or_default())
        .collect();
    registry
        .plain_body_arg_indices(command, &texts)
        .into_iter()
        .filter_map(|at| args.literal_at(at).map(str::to_owned))
        .collect()
}

/// The namespace a script runs in: the one its command names, looked up from
/// `around`, or else `around` itself.
fn script_namespace(named: Option<&str>, around: Option<&str>) -> Option<String> {
    match named {
        Some(named) => crate::realm::qualify_namespace(around.unwrap_or("::"), named),
        None => around.map(str::to_owned),
    }
}

/// The jumps a call may make to a procedure or method of `body`.
pub(super) fn body_jumps(
    body: &Script,
    params: &[String],
    namespace: &str,
    classes: &CfgCommandClasses,
    bindings: &ModuleCommandBindings,
    substitutions: &mut BodySubstitutions<'_>,
) -> ProcedureJumps {
    let registry = substitutions.registry;
    let execution_namespace = crate::ir::ExecutionNamespace::exact(namespace);
    let mut found = BodyJumps {
        classes,
        bindings,
        registry,
        namespace,
        params,
        computed: false,
        jumps: ProcedureJumps::default(),
    };
    crate::ir::for_each_statement(body, &mut |stmt| {
        bindings.for_each_resolved_invocation(stmt, namespace, |target, words| {
            found.run(target, words.arguments(), None, 1, 0);
        });
        let computed = std::mem::take(&mut found.computed);
        if let Some(words) = crate::ir_helpers::statement_command_words(stmt) {
            found.settle_computed(computed, &words);
            found.run_unnamed(&words, 1);
            let resolve = |head: &str| bindings.resolved_embedded_head(head, &execution_namespace);
            let scripts = crate::ir_helpers::commands_of_scripts(&words, registry, Some(&resolve));
            for words in scripts.all_commands() {
                found.run_command(words);
            }
        } else if computed {
            found.jumps.own = LoopJumps::EITHER;
        }
        for words in substitutions.get(stmt).all_commands() {
            found.run_command(words);
        }
    });
    found.jumps
}

/// Collects the jumps of the commands one procedure body runs.
struct BodyJumps<'a> {
    classes: &'a CfgCommandClasses,
    bindings: &'a ModuleCommandBindings,
    registry: &'a CommandRegistry,
    namespace: &'a str,
    params: &'a [String],
    /// A command just run evaluates a script that is not known text.
    computed: bool,
    jumps: ProcedureJumps,
}

impl BodyJumps<'_> {
    /// Add the jumps of a command the body runs.
    fn run_command(&mut self, words: &[CommandWord]) {
        self.run_words(words, None, 1, 0);
        let computed = std::mem::take(&mut self.computed);
        self.settle_computed(computed, words);
        self.run_unnamed(words, 1);
    }

    /// Where the command `words` runs a `computed` script, note the parameters
    /// it is made of, or else that it may make any jump.
    fn settle_computed(&mut self, computed: bool, words: &[CommandWord]) {
        if !computed {
            return;
        }
        for word in words.iter().filter(|word| word.literal().is_none()) {
            let name = word.text.strip_prefix('$').map(|name| {
                name.strip_prefix('{')
                    .and_then(|name| name.strip_suffix('}'))
                    .unwrap_or(name)
            });
            let at = name.and_then(|name| self.params.iter().position(|param| param == name));
            match at {
                Some(at)
                    if at + 1 == self.params.len() && is_variadic_formal_name(&self.params[at]) =>
                {
                    self.jumps.script_params.rest = Some(at);
                }
                Some(at) if !word.expanded => {
                    self.jumps.script_params.at.insert(at);
                }
                _ => self.jumps.own = LoopJumps::EITHER,
            }
        }
    }

    /// Add the jumps of the command `words`, if its name is computed.
    fn run_unnamed(&mut self, words: &[CommandWord], calls: u32) {
        if words.first().is_some_and(|head| head.literal().is_none()) {
            let args: Vec<_> = words[1..]
                .iter()
                .map(CommandWord::invocation_word)
                .collect();
            let args = InvocationArguments::structured(&args);
            self.jumps.own.add(self.classes.unnamed_jumps(args, calls));
        }
    }

    /// Add the jumps of the command `words`, whose name is looked up in
    /// `within`, or else in the body's namespace.
    fn run_words(&mut self, words: &[CommandWord], within: Option<&str>, calls: u32, depth: u32) {
        let (bindings, namespace) = (self.bindings, within.unwrap_or(self.namespace));
        bindings.for_each_resolved_command_words(words, namespace, |target, words| {
            self.run(target, words.arguments(), within, calls, depth);
        });
    }

    /// Add the jumps of `target` run with `args` inside `calls` calls,
    /// counted from the one whose completion is asked for.
    fn run(
        &mut self,
        target: &crate::command_binding::ResolvedCommandTarget,
        args: InvocationArguments<'_>,
        within: Option<&str>,
        calls: u32,
        depth: u32,
    ) {
        if !target.registry_backed {
            // Reached with no call left only as what a `tailcall` leaves for.
            if calls == 0 {
                self.jumps.tail_calls.insert(target.command.clone());
            }
            return;
        }
        let command = target.command.as_str();
        self.jumps
            .own
            .add(self.classes.completion_jumps(command, args, calls));
        self.jumps
            .beyond
            .add(self.classes.outer_completion_jumps(command, args, calls));
        if depth > MAX_SCRIPT_DEPTH {
            self.jumps.own = LoopJumps::EITHER;
            return;
        }
        self.computed |= self
            .classes
            .runs_computed_script(command, args, self.registry);
        for words in begun_commands(command, args, self.registry) {
            self.run_words(&words, within, calls, depth + 1);
        }
        if let Some(calls) = self.classes.tailcall_depth(command, calls) {
            let (bindings, namespace) = (self.bindings, within.unwrap_or(self.namespace));
            bindings.for_each_resolved_command_in_arguments(args, namespace, |target, words| {
                self.run_tail_call(target, words.arguments(), within, calls, depth + 1);
            });
        }
        for script in other_frame_scripts(command, args, self.registry) {
            let Some(text) = script.text else {
                self.computed = true;
                continue;
            };
            let commands = crate::ir_helpers::commands_of_script(&text, self.registry, None);
            let around = within.or(Some(self.namespace));
            let inner = script_namespace(script.namespace.as_deref(), around);
            for words in commands.all_commands() {
                self.run_words(words, inner.as_deref(), calls + script.calls, depth + 1);
            }
        }
    }

    /// [`Self::run`] of the command a `tailcall` leaves for, whose scripts no
    /// walk of the body has seen.
    fn run_tail_call(
        &mut self,
        target: &crate::command_binding::ResolvedCommandTarget,
        args: InvocationArguments<'_>,
        within: Option<&str>,
        calls: u32,
        depth: u32,
    ) {
        self.run(target, args, within, calls, depth);
        for script in own_frame_scripts(target, args, self.registry) {
            let commands = crate::ir_helpers::commands_of_script(&script, self.registry, None);
            for words in commands.jumping_commands() {
                self.run_words(words, within, calls, depth);
            }
        }
    }
}

/// The jumps a call may make to one of the methods of `module`.
fn method_jumps(
    module: &crate::ir::Module,
    registry: &CommandRegistry,
    bindings: &ModuleCommandBindings,
    procedures: &HashMap<String, UpvarInfo>,
) -> LoopJumps {
    let mut jumps = module.oo_evidence.forwarded_jumps;
    let methods = module
        .methods
        .values()
        .chain(module.redefined_methods.values().flatten());
    let mut substitutions = BodySubstitutions::new(registry);
    let classes = CfgCommandClasses::from_registry(registry);
    for method in methods {
        let namespace = method.execution_namespace.for_head("").unwrap_or("::");
        let own = body_jumps(
            &method.body,
            &method.params,
            namespace,
            &classes,
            bindings,
            &mut substitutions,
        );
        jumps.add(own.own);
        if !own.script_params.is_empty() {
            return LoopJumps::EITHER;
        }
        for callee in &own.tail_calls {
            jumps.add(
                procedures
                    .get(callee)
                    .map_or_default(|info| info.loop_jumps),
            );
        }
    }
    jumps
}

impl CfgBuilder<'_> {
    /// The jumps of the command `target` run with `args` inside `calls` calls
    /// made from this frame.
    fn target_jumps(
        &self,
        target: &crate::command_binding::ResolvedCommandTarget,
        args: InvocationArguments<'_>,
        within: Option<&str>,
        calls: u32,
        depth: u32,
    ) -> LoopJumps {
        let command = target.command.as_str();
        let mut jumps = LoopJumps::default();
        if calls == 0 {
            jumps = self.command_bindings.jumps().of_trace(command);
        }
        if !target.registry_backed {
            if calls == 0 {
                if let Some(info) = self.called.upvar_procs.get(command) {
                    if info.jump_scripts.takes_computed(args) {
                        return LoopJumps::EITHER;
                    }
                    jumps.add(info.loop_jumps);
                }
                jumps.add(self.passed_script_jumps(args));
            }
            return jumps;
        }
        if depth > MAX_SCRIPT_DEPTH
            || self
                .command_classes
                .runs_computed_script(command, args, self.registry)
        {
            return LoopJumps::EITHER;
        }
        jumps.add(self.command_classes.completion_jumps(command, args, calls));
        if calls == 0 {
            jumps.add(self.callback_jumps(command, args, within));
        }
        for words in begun_commands(command, args, self.registry) {
            self.for_each_target(&words, within, |target, args| {
                jumps.add(self.target_jumps(target, args, within, calls, depth + 1));
            });
        }
        if let Some(calls) = self.command_classes.tailcall_depth(command, calls)
            && let Some(namespace) = within.or_else(|| self.invocation_namespace.for_head(""))
        {
            self.command_bindings
                .for_each_resolved_command_in_arguments(args, namespace, |target, words| {
                    let args = words.arguments();
                    jumps.add(self.target_jumps(target, args, within, calls, depth + 1));
                    for script in own_frame_scripts(target, args, self.registry) {
                        jumps.add(self.script_text_jumps(&script, within, calls, depth + 1));
                    }
                });
        }
        for script in other_frame_scripts(command, args, self.registry) {
            let Some(text) = script.text else {
                return LoopJumps::EITHER;
            };
            let around = within.or_else(|| self.invocation_namespace.for_head(""));
            let inner = script_namespace(script.namespace.as_deref(), around);
            let calls = calls + script.calls;
            jumps.add(self.script_text_jumps(&text, inner.as_deref(), calls, depth + 1));
        }
        jumps
    }

    /// The jumps the command prefixes that `command` calls as part of this
    /// call may make (`lsort -command cmp`).
    fn callback_jumps(
        &self,
        command: &str,
        args: InvocationArguments<'_>,
        within: Option<&str>,
    ) -> LoopJumps {
        let mut jumps = LoopJumps::default();
        let any = self.command_bindings.jumps().procedures;
        if !any.any() {
            return jumps;
        }
        let texts: Vec<&str> = (0..args.len())
            .map(|at| args.literal_at(at).unwrap_or_default())
            .collect();
        let surface = self.registry.own_surface_query();
        let rules = tcl_syntax::word_rules::WordValueRules::of_profile(self.registry.profile());
        for at in self
            .registry
            .arg_indices_for_role(command, &texts, ArgRole::CommandPrefix)
        {
            if self
                .registry
                .script_timing(command, &texts, at, surface)
                .is_some_and(|timing| timing != tcl_registry::ScriptTiming::SameInvocation)
            {
                continue;
            }
            let head = args
                .literal_at(at)
                .and_then(|prefix| Some(rules.split_list(prefix).ok()?.first()?.to_string()));
            let namespace = within.or_else(|| self.invocation_namespace.for_head(""));
            let (Some(head), Some(namespace)) = (head, namespace) else {
                return any;
            };
            for target in self.command_bindings.targets(&head, namespace) {
                if let Some(info) = self.called.upvar_procs.get(&target.command) {
                    jumps.add(info.loop_jumps);
                }
            }
        }
        jumps
    }

    /// The jumps of the commands `script` runs inside `calls` calls, in the
    /// namespace `within` where the command that runs it names one.
    fn script_text_jumps(
        &self,
        script: &str,
        within: Option<&str>,
        calls: u32,
        depth: u32,
    ) -> LoopJumps {
        let mut jumps = LoopJumps::default();
        let resolve = self.embedded_head_resolver();
        let commands = crate::ir_helpers::commands_of_script(script, self.registry, Some(&resolve));
        for words in commands.jumping_commands() {
            self.for_each_target(words, within, |target, args| {
                jumps.add(self.target_jumps(target, args, within, calls, depth));
            });
        }
        jumps
    }

    /// The jumps a `return -code break` in one of `args`, or in all of them
    /// joined, makes if the procedure called runs it as a script (`uplevel 1
    /// $body`, `eval $args`): it returns from the procedure.
    fn passed_script_jumps(&self, args: InvocationArguments<'_>) -> LoopJumps {
        let words: Vec<&str> = (0..args.len())
            .filter_map(|index| args.literal_at(index))
            .collect();
        let mut jumps = LoopJumps::default();
        for script in words.iter().filter(|word| word.contains([' ', '\t', '\n'])) {
            jumps.add(self.script_text_jumps(script, None, 1, 0));
        }
        if words.len() > 1 && args.are_all_literals() {
            jumps.add(self.script_text_jumps(&words.join(" "), None, 1, 0));
        }
        jumps
    }

    /// Visit what `words` may run, its name looked up in `within`, or else in
    /// this frame's namespace.
    fn for_each_target(
        &self,
        words: &[CommandWord],
        within: Option<&str>,
        mut visit: impl FnMut(&crate::command_binding::ResolvedCommandTarget, InvocationArguments<'_>),
    ) {
        if let Some(head) = words.first().and_then(CommandWord::literal)
            && let Some(namespace) = within.or_else(|| self.invocation_namespace.for_head(head))
        {
            self.command_bindings.for_each_resolved_command_words(
                words,
                namespace,
                |target, words| visit(target, words.arguments()),
            );
        }
    }

    /// Whether `words` may dispatch a method, in a module where a method
    /// makes a jump: which one it runs is not known.
    fn method_jumps(&self, words: &[CommandWord]) -> LoopJumps {
        let jumps = self.command_bindings.jumps().methods;
        let dispatches = jumps.any()
            && words
                .first()
                .and_then(CommandWord::literal)
                .is_none_or(|head| {
                    self.registry.method_dispatch_keyword(head).is_some()
                        || self.head_is_unseen(
                            &self.command_bindings,
                            head,
                            &[],
                            super::upvar_info::ComputedCommand::InText,
                        )
                });
        if dispatches {
            jumps
        } else {
            LoopJumps::default()
        }
    }

    /// The jumps of the command `words`, if its name is computed: those of any
    /// procedure, and those of a `break` or `return` it may be.
    fn unnamed_jumps(&self, words: &[CommandWord]) -> LoopJumps {
        if words.first().is_none_or(|head| head.literal().is_some()) {
            return LoopJumps::default();
        }
        let args: Vec<_> = words[1..]
            .iter()
            .map(CommandWord::invocation_word)
            .collect();
        let mut jumps = self.command_bindings.jumps().procedures;
        jumps.add(
            self.command_classes
                .unnamed_jumps(InvocationArguments::structured(&args), 0),
        );
        jumps
    }

    /// Whether `words` runs code the module cannot see, which is taken to
    /// leave a loop only where nothing else in the loop does.
    fn may_end_an_endless_loop(&self, words: &[CommandWord]) -> bool {
        self.loop_stack
            .last()
            .is_some_and(|(end, _)| self.endless_loops.contains(end))
            && self.command_bindings.holds_a_command_table()
            && self.command_reaches_unseen(
                &self.command_bindings,
                words,
                super::upvar_info::ComputedCommand::InText,
                0,
            )
    }

    /// Note that the loop left at `end` shows no way out: its condition always
    /// holds and nothing in its body breaks. A command in it that the module
    /// cannot see may still do so.
    pub(super) fn record_endless_loop(
        &mut self,
        condition: &crate::expr_ast::ExprNode,
        body: &Script,
        end: &str,
    ) {
        if self.faithful_exceptions
            && super::holds(condition, &crate::tcl_expr_eval::Env::default())
            && !self.script_jumps(body, 0).breaks
        {
            self.endless_loops.insert(end.to_owned());
        }
    }

    /// The jumps the commands a substitution runs may make.
    pub(super) fn command_jumps<'w>(
        &self,
        commands: impl IntoIterator<Item = &'w Vec<CommandWord>>,
    ) -> LoopJumps {
        let mut jumps = LoopJumps::default();
        for words in commands {
            jumps.breaks |= self.may_end_an_endless_loop(words);
            jumps.add(self.method_jumps(words));
            jumps.add(self.unnamed_jumps(words));
            self.for_each_target(words, None, |target, args| {
                jumps.add(self.target_jumps(target, args, None, 0, 0));
            });
        }
        jumps
    }

    /// The jumps the command `stmt` calls, and those its words run, may make.
    fn statement_jumps(&self, stmt: &Statement) -> LoopJumps {
        let mut jumps = self.command_jumps(self.substitutions_of(stmt).jumping_commands());
        if stmt.is_return_barrier() {
            return jumps;
        }
        if let Statement::UpFrame { body, .. } = stmt {
            jumps.add(self.script_jumps(body, 0));
        }
        if let Some(words) = crate::ir_helpers::statement_command_words(stmt) {
            jumps.add(self.command_jumps([&words]));
            let resolve = self.embedded_head_resolver();
            let scripts =
                crate::ir_helpers::commands_of_scripts(&words, self.registry, Some(&resolve));
            jumps.add(self.command_jumps(scripts.jumping_commands()));
        }
        jumps
    }

    /// Whether `stmt` jumps only if its computed name (`$cmd`) is that of a
    /// `break` or the like, which has written nothing when it does.
    fn only_a_builtin_jumps(&self, stmt: &Statement) -> bool {
        let Some(words) = crate::ir_helpers::statement_command_words(stmt) else {
            return false;
        };
        words.first().is_some_and(|head| head.literal().is_none())
            && !self.command_bindings.jumps().procedures.any()
            && !self.method_jumps(&words).any()
            && !self.may_end_an_endless_loop(&words)
            && self
                .substitutions_of(stmt)
                .jumping_commands()
                .next()
                .is_none()
    }

    /// The jumps out of `script`, which the graph keeps inside one statement.
    /// A loop takes those of its own body, and a `catch` every one.
    pub(super) fn script_jumps(&self, script: &Script, depth: u32) -> LoopJumps {
        if super::MAX_LOWER_DEPTH.exceeded(depth) {
            return LoopJumps::EITHER;
        }
        let mut jumps = LoopJumps::default();
        for stmt in &script.statements {
            jumps.add(self.statement_jumps(stmt));
            jumps.add(self.nested_script_jumps(stmt, depth));
        }
        jumps
    }

    /// [`Self::script_jumps`] of the scripts `stmt` holds, with those of the
    /// conditions it evaluates.
    pub(super) fn nested_script_jumps(&self, stmt: &Statement, depth: u32) -> LoopJumps {
        let mut jumps = LoopJumps::default();
        match stmt {
            Statement::For { condition, .. } | Statement::While { condition, .. } => {
                jumps.add(self.condition_jumps(condition));
            }
            Statement::If { clauses, .. } => {
                for clause in clauses {
                    jumps.add(self.condition_jumps(&clause.condition));
                }
            }
            _ => {}
        }
        if let Statement::For { init, .. } = stmt {
            jumps.add(self.script_jumps(init, depth + 1));
        } else if !matches!(
            stmt,
            Statement::While { .. } | Statement::Foreach { .. } | Statement::Catch { .. }
        ) {
            for body in crate::ir_helpers::nested_bodies(stmt) {
                jumps.add(self.script_jumps(body, depth + 1));
            }
        }
        jumps
    }

    /// The jumps the substitutions of `condition` may make.
    pub(super) fn condition_jumps(&self, condition: &crate::expr_ast::ExprNode) -> LoopJumps {
        if !crate::ir_helpers::expr_has_command(condition) {
            return LoopJumps::default();
        }
        self.command_jumps(self.condition_commands(condition).jumping_commands())
    }

    /// The commands the substitutions of `condition` run.
    pub(super) fn condition_commands(
        &self,
        condition: &crate::expr_ast::ExprNode,
    ) -> crate::ir_helpers::EvaluatedCommandSubstitutions {
        let resolve = self.embedded_head_resolver();
        crate::ir_helpers::expression_command_substitutions(
            condition,
            self.registry,
            Some(&resolve),
        )
    }

    /// Whether `command` is only ever the builtin the registry has under that
    /// name here, or is no name the module binds.
    pub(super) fn is_its_builtin(&self, command: &str) -> bool {
        self.only_runs(command, command, false)
    }

    /// Whether `command` runs the registry command `builtin` here and nothing
    /// else, or is no name the module binds. `prepended` allows it an alias's
    /// own arguments.
    pub(super) fn only_runs(&self, command: &str, builtin: &str, prepended: bool) -> bool {
        let Some(namespace) = self.invocation_namespace.for_head(command) else {
            return true;
        };
        let own = tcl_syntax::naming::normalise_qualified_name(builtin);
        self.command_bindings
            .targets(command, namespace)
            .iter()
            .all(|target| {
                target.registry_backed
                    && (prepended || target.prepended.is_empty())
                    && tcl_syntax::naming::normalise_qualified_name(&target.command) == own
            })
    }

    /// Whether a jump the statements of this build make besides a plain one
    /// has a loop to leave.
    pub(super) fn tracks_jumps(&self) -> bool {
        self.faithful_exceptions && !self.plain_command_dispatch && !self.loop_stack.is_empty()
    }

    /// Let control leave `block` for the targets of the loop around it that
    /// `jumps` names, and return the block it goes on in.
    pub(super) fn fork_jumps(&mut self, block: String, jumps: LoopJumps, span: Span) -> String {
        if !jumps.any() || !self.tracks_jumps() || self.block_mut(&block).terminator.is_some() {
            return block;
        }
        let Some((break_target, continue_target)) = self.loop_stack.last().cloned() else {
            return block;
        };
        let next = self.new_block("jump_next");
        self.copy_command_boundary(&block, &next);
        let mut targets = vec![next.clone()];
        targets.extend(jumps.breaks.then_some(break_target));
        targets.extend(continue_target.filter(|_| jumps.continues));
        for (from, to) in self.branch_to_any(&block, &targets, Some(span)) {
            if targets[1..].contains(&to) {
                let edge = (self.bid(&from), self.bid(&to));
                self.possible_jumps.insert(edge);
            }
        }
        next
    }

    /// Lower a statement that is no control structure, with an edge for each
    /// jump it may make.
    pub(super) fn push_jumping_statement(&mut self, stmt: &Statement, current: &str) -> String {
        let jumps = if self.tracks_jumps() {
            self.statement_jumps(stmt)
        } else {
            LoopJumps::default()
        };
        let nothing_ran = jumps.any() && self.only_a_builtin_jumps(stmt);
        let held = self.block_mut(current).statements.len();
        self.push_plain_statement(current, stmt);
        if !jumps.any() {
            return current.to_owned();
        }
        // A statement that stores nothing leaves from one state; one that ends
        // the block has none after it.
        let block = self.block_mut(current);
        let split = nothing_ran
            || block.terminator.is_some()
            || block.statements[held..].iter().any(may_store);
        let after = if split {
            let stored = block.statements.split_off(held);
            let terminator = block.terminator.take();
            let after = self.fork_jumps(current.to_owned(), jumps, stmt.span());
            let block = self.block_mut(&after);
            block.statements = stored;
            block.terminator = terminator;
            if let Some(last) = self
                .throw_blocks
                .as_mut()
                .and_then(|blocks| blocks.last_mut())
                && last == current
            {
                last.clone_from(&after);
            }
            after
        } else {
            current.to_owned()
        };
        if nothing_ran {
            return after;
        }
        self.fork_jumps(after, jumps, stmt.span())
    }
}

/// Whether what `stmt` leaves may differ from what it finds.
fn may_store(stmt: &Statement) -> bool {
    match stmt {
        Statement::Barrier { .. } => false,
        Statement::Call { defs, .. } => {
            !defs.is_empty()
                || stmt.synthetic_marker() == Some(crate::ir::SyntheticMarker::FrameLink)
        }
        _ => true,
    }
}

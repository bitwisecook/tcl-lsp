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

//! The first read of a variable that source text spells before it sets it.
//!
//! A loop whose condition the CFG cannot place keeps its body as text, and an
//! expression or nested script may hold a read no statement anchors. The walk
//! follows the text in evaluation order: a variable is set after a branch only
//! where every path that goes on sets it, by a write, a link or a satisfied
//! `[info exists x]`. A loop's first pass is the one read, and it may not run.

use std::borrow::Cow;

use tcl_binding::existence_query::QueryReading;
use tcl_lexer::variable_names::split_element_ref;
use tcl_lexer::{LexerConfig, Span, TokenType};
use tcl_registry::clause_grammar::{ClauseTiming, LoopPhase};
use tcl_registry::evaluation_context::ScriptFrame;
use tcl_registry::facts::FactView as Registry;
use tcl_registry::hover::ScriptTiming;
use tcl_registry::registry::{ControlArmSemantics, MethodDispatchKind};
use tcl_registry::{ArgRole, CaseListSpec, Traits};
use tcl_source::limits::MAX_BRACKET_TEXT_DEPTH;
use tcl_source::segment::{SegmentedCommand, segment_commands_with_offset_and_config};
use tcl_syntax::case_list::split_case_list;
use tcl_syntax::naming::{is_qualified, key_tail, without_leading_colons};
use tcl_syntax::word_rules::WordValueRules;

use super::super::helpers::ShippedCommands;
use super::super::helpers::bound_atoms;
use super::spelled_calls::{Answer, CallShape, CallWalk, Departure, Protected, handled_codes};

/// The variable `name` is of, without its element or a leading `::`.
pub(super) fn variable_base(name: &str) -> &str {
    tcl_syntax::naming::split_array_name_braced(without_leading_colons(name), true).0
}

/// The key of the array element `name`, if nothing is substituted in it.
fn literal_key(name: &str) -> Option<&str> {
    tcl_syntax::naming::split_array_name_braced(name, true)
        .1
        .filter(|key| !key.contains(['$', '[', '\\']))
}

fn authored_span(base: u32, start: usize, len: usize) -> Span {
    let offset = |at: usize| base.saturating_add(u32::try_from(at).unwrap_or(u32::MAX));
    Span::new(offset(start), offset(start + len))
}

/// Word `word` of `command` as `script` spells it, up to the next one.
fn raw_word<'s>(command: &SegmentedCommand, word: usize, script: &'s str) -> Option<&'s str> {
    let start = command.argv.get(word)?.span.start() as usize;
    let next = command.argv.get(word + 1);
    let end = next.map_or(command.span.end(), |next| next.span.start()) as usize;
    script.get(start..end.min(script.len()))
}

/// Whether a case command runs one of its arms whatever its subject is, or
/// `None` where the call is no case command.
pub(super) fn always_runs_an_arm(
    head: &str,
    args: &[&str],
    registry: Registry<'_>,
) -> Option<bool> {
    let (case, layout) = registry.case_invocation(head, args, registry.own_surface_query())?;
    let last = if let Some(list) = layout.clause_list_index {
        let list = *args.get(list)?;
        split_case_list(list, &case.shape())
            .last()
            .and_then(|clause| list.get(clause.pattern?.content_range()))
    } else {
        layout
            .inline_clause_start
            .and_then(|start| case.inline_clauses(args, start))
            .and_then(|clauses| args.get(clauses.last()?.pattern_index).copied())
    };
    Some(last.is_some_and(|pattern| case.exhaustive_keyword_patterns.contains(&pattern)))
}

/// Whether the call runs one of its words once per pass.
pub(super) fn is_loop(head: &str, args: &[&str], registry: Registry<'_>) -> bool {
    registry.clause_plan(head, args).is_some_and(|plan| {
        plan.clauses.iter().any(|clause| {
            matches!(
                clause.timing,
                ClauseTiming::PerIteration | ClauseTiming::LoopFixture(_)
            )
        })
    })
}

/// The scalars `text` destroys, in its own scripts at any depth.
pub(super) fn unset_names(text: &str, registry: Registry<'_>, config: LexerConfig) -> Vec<String> {
    target_names(text, registry, config, true)
}

/// The scalars `text` sets, in its own scripts at any depth.
pub(super) fn set_names(text: &str, registry: Registry<'_>, config: LexerConfig) -> Vec<String> {
    target_names(text, registry, config, false)
}

fn target_names(
    text: &str,
    registry: Registry<'_>,
    config: LexerConfig,
    destroyed: bool,
) -> Vec<String> {
    let mut names = Vec::new();
    collect_target_names(text, registry, config, (destroyed, 0), &mut names);
    names.sort_unstable();
    names.dedup();
    names
}

pub(super) fn commands(script: &str, config: LexerConfig) -> Vec<SegmentedCommand> {
    segment_commands_with_offset_and_config(script, 0, config)
}

fn collect_target_names(
    text: &str,
    registry: Registry<'_>,
    config: LexerConfig,
    (destroyed, depth): (bool, u32),
    names: &mut Vec<String>,
) {
    if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
        return;
    }
    for command in commands(text, config) {
        let Some((head, args)) = command.texts.split_first() else {
            continue;
        };
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        if registry
            .call_traits(head, &words)
            .contains(Traits::DESTROYS_VARIABLE)
            == destroyed
        {
            let targets = registry.arg_indices_for_role(head, &words, ArgRole::VarWrite);
            names.extend(
                targets
                    .into_iter()
                    .filter_map(|index| words.get(index))
                    .filter(|name| !name.contains(['$', '[', '(', ':']))
                    .map(|name| (*name).to_owned()),
            );
        }
        for index in registry.arg_indices_for_role(head, &words, ArgRole::Body) {
            if let Some(body) = words.get(index) {
                collect_target_names(body, registry, config, (destroyed, depth + 1), names);
            }
        }
    }
}

/// Whether a command `text` runs writes the global `name` by its rooted name.
pub(super) fn writes_global(
    text: &str,
    name: &str,
    registry: Registry<'_>,
    config: LexerConfig,
    depth: u32,
) -> bool {
    !MAX_BRACKET_TEXT_DEPTH.exceeded(depth)
        && commands(text, config).iter().any(|command| {
            let Some((head, args)) = command.texts.split_first() else {
                return false;
            };
            let words: Vec<&str> = args.iter().map(String::as_str).collect();
            let word = |role| {
                let indices = registry.arg_indices_for_role(head, &words, role);
                indices
                    .into_iter()
                    .filter_map(|index| words.get(index).copied())
            };
            word(ArgRole::VarWrite).any(|written| {
                without_leading_colons(written) != written && variable_base(written) == name
            }) || word(ArgRole::Body)
                .any(|body| writes_global(body, name, registry, config, depth + 1))
        })
}

fn defines_a_procedure(registry: Registry<'_>, head: &str, words: &[&str]) -> bool {
    registry
        .call_traits(head, words)
        .contains(Traits::DEFINES_PROCEDURE)
}

/// The script words the call runs where it is, before it returns.
pub(super) fn scripts_in_frame(registry: Registry<'_>, head: &str, words: &[&str]) -> Vec<usize> {
    if defines_a_procedure(registry, head, words) {
        return Vec::new();
    }
    let mut scripts = registry.arg_indices_for_role(head, words, ArgRole::Body);
    if !scripts.is_empty()
        && let Some(invocation) =
            registry.resolve_invocation(head, words, registry.own_surface_query())
    {
        scripts.retain(|&index| {
            invocation
                .script_argument_context(index)
                .is_none_or(|context| {
                    context.frame == ScriptFrame::Relative(0)
                        && context.timing == ScriptTiming::SameInvocation
                })
        });
    }
    scripts
}

/// How a command head the document defines behaves, `None` for one it leaves
/// alone.
type OwnCommand<'a> = dyn Fn(&str) -> Option<Ending> + 'a;

/// Whether a procedure is sure to fail.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Ending {
    Fails,
    Unknown,
}

/// Whether the script `text` is sure to raise an error, and does nothing the
/// registry has no account of before that.
pub(super) fn always_raises(
    text: &str,
    registry: Registry<'_>,
    config: LexerConfig,
    own: &OwnCommand<'_>,
) -> bool {
    for command in commands(text, config) {
        let Some((head, args)) = command.texts.split_first() else {
            continue;
        };
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        if let Some(ending) = own(head) {
            return ending == Ending::Fails;
        }
        let traits = registry.call_traits(head, &words);
        if traits.contains(Traits::CATCHABLE_THROW) {
            return true;
        }
        if registry.get(without_leading_colons(head)).is_none()
            || traits.intersects(Traits::TERMINATES_BLOCK | Traits::TRANSFERS_CONTROL)
            || words.iter().any(|word| word.contains('['))
            || registry.frame_effect(head).is_some()
            || !registry
                .arg_indices_for_role(head, &words, ArgRole::Body)
                .is_empty()
        {
            return false;
        }
    }
    false
}

/// Whether the procedure body `text` leaves, before it writes through a link
/// to another frame, whatever its caller passes.
pub(super) fn leaves_before_writing(
    text: &str,
    registry: Registry<'_>,
    config: LexerConfig,
    own: &OwnCommand<'_>,
) -> bool {
    let mut linked = Vec::new();
    for command in commands(text, config) {
        let Some((head, args)) = command.texts.split_first() else {
            continue;
        };
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        let traits = registry.call_traits(head, &words);
        if let Some(ending) = own(head) {
            return ending == Ending::Fails;
        }
        if registry.get(without_leading_colons(head)).is_none()
            || traits.contains(Traits::REPLACES_FRAME)
            || words.iter().any(|word| word.contains('['))
        {
            return false;
        }
        if traits.contains(Traits::TERMINATES_BLOCK) {
            return true;
        }
        if traits.contains(Traits::CREATES_SCOPE_ALIAS) {
            linked.extend(words.iter().map(|word| variable_base(word).to_owned()));
            continue;
        }
        let writes = registry.arg_indices_for_role(head, &words, ArgRole::VarWrite);
        if registry.frame_effect(head).is_some()
            || !registry
                .arg_indices_for_role(head, &words, ArgRole::Body)
                .is_empty()
            || writes
                .into_iter()
                .filter_map(|index| words.get(index))
                .any(|name| {
                    name.contains('$') || linked.iter().any(|link| link == variable_base(name))
                })
        {
            return false;
        }
    }
    false
}

/// The plain names the script at `text` gives the commands `own` answers for,
/// inside a script it catches.
pub(super) fn names_given_to(
    text: &str,
    registry: Registry<'_>,
    config: LexerConfig,
    own: &dyn Fn(&str) -> bool,
) -> Vec<String> {
    let mut names = Vec::new();
    for (command, caught) in calls_of(text, registry, config, own) {
        if caught {
            names.extend(command.texts.into_iter().skip(1).filter(|word| {
                tcl_syntax::naming::is_bare_var_name(word) && !is_qualified(word.as_bytes())
            }));
        }
    }
    names.sort_unstable();
    names.dedup();
    names
}

/// The calls the script at `text` makes of the commands `own` answers for, at
/// any depth, and whether it catches each.
pub(super) fn calls_of(
    text: &str,
    registry: Registry<'_>,
    config: LexerConfig,
    own: &dyn Fn(&str) -> bool,
) -> Vec<(SegmentedCommand, bool)> {
    let mut calls = Vec::new();
    collect_calls(text, registry, config, own, &mut calls, (false, 0));
    calls
}

fn collect_calls(
    text: &str,
    registry: Registry<'_>,
    config: LexerConfig,
    own: &dyn Fn(&str) -> bool,
    calls: &mut Vec<(SegmentedCommand, bool)>,
    (caught, depth): (bool, u32),
) {
    if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
        return;
    }
    for command in commands(text, config) {
        let Some((head, args)) = command.texts.split_first() else {
            continue;
        };
        if own(head) {
            calls.push((command, caught));
            continue;
        }
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        for index in registry.arg_indices_for_role(head, &words, ArgRole::Body) {
            if let Some(body) = words.get(index) {
                let caught = caught
                    || registry.control_arm_semantics(head, &words, index)
                        == Some(ControlArmSemantics::CompletionBoundary);
                collect_calls(body, registry, config, own, calls, (caught, depth + 1));
            }
        }
    }
}

/// The variables and elements `text` substitutes, as it spells them.
pub(in super::super) fn spelled_names(text: &str, config: LexerConfig) -> Vec<String> {
    text.match_indices('$')
        .filter_map(|(at, _)| {
            let reference = tcl_lexer::scan_var_ref(text.as_bytes(), at, config)
                .ok()
                .flatten()?;
            let name = std::str::from_utf8(reference.name).ok()?;
            Some(name.to_owned())
        })
        .collect()
}

/// How a walk leaves the scripts it is in.
#[derive(Default)]
struct Exit {
    /// Whether the script walked last ends in a command that leaves it.
    script: bool,
    /// Whether a command being walked leaves while its words are read.
    command: bool,
    /// Where the command that leaves the outermost script ends.
    after: Option<u32>,
    /// How that command leaves it.
    how: Departure,
}

/// How a call names the variable.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Naming {
    Word,
    /// Only as an element of a list.
    Listed,
    No,
}

/// Whether a call may set the variable.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Setting {
    /// Through the name it was given, or takes by default.
    ByName,
    /// In a script of the callee that spells it.
    Spelled,
    /// Either way, by means the binding walk does not follow: a command that
    /// takes over the callee's frame, or a link whose name it cannot tell.
    OutOfSight,
    No,
}

/// What a call of the head it is given may do to the variable.
type SetsVariable<'a> = dyn Fn(&str, Naming) -> Setting + 'a;

/// How the walk takes the loops around it.
#[derive(Default)]
struct Loops {
    /// Whether one is taken to run, so what it sets is set after it.
    run: bool,
    /// What their variables hold on the first pass, while that is the pass
    /// being walked, and whether it settled a condition.
    first_pass: Vec<(String, String)>,
    settled: std::cell::Cell<bool>,
    /// Whether the body being walked may end a pass with the variable unset.
    cut_short: bool,
    /// Whether it may leave the loop with the variable unset.
    broken: bool,
}

/// The scripts around the walk whose errors are caught.
#[derive(Default)]
struct CaughtScripts {
    depth: u32,
    /// Whether what set the variable may have done nothing: such a script,
    /// which may have failed first, or a match that no arm made.
    set: bool,
}

/// What one variable's text says of it so far.
pub(super) struct SpelledReads<'a> {
    base: &'a str,
    /// The key, if the variable is an array's element under a literal one.
    key: Option<&'a str>,
    registry: Registry<'a>,
    config: LexerConfig,
    bound: bool,
    exit: Exit,
    /// Whether the procedure a call spells may set the variable, given whether
    /// the call names it.
    sets_by_name: Option<&'a SetsVariable<'a>>,
    /// Whether a shipped command given the name counts as a read of it, where
    /// the walk only vouches for a read found otherwise.
    vouches: bool,
    /// Whether such a call in a script that is caught, or a command in a
    /// template, set it.
    helped: bool,
    caught: CaughtScripts,
    /// Where the walk first came to a read of the variable.
    seen_at: Option<u32>,
    /// Where it was first set, while it stays set.
    bound_at: Option<u32>,
    /// The calls that define a procedure, whose body has its own variables.
    definitions: Vec<Span>,
    loops: Loops,
    /// Whether the script at a place is one its call never runs.
    skips: Option<&'a dyn Fn(Span) -> bool>,
    /// The commands the document imports.
    imports: Option<&'a ShippedCommands<'a>>,
}

impl<'a> SpelledReads<'a> {
    pub(super) fn new(
        name: &'a str,
        registry: Registry<'a>,
        config: LexerConfig,
        bound: bool,
    ) -> Self {
        Self {
            base: variable_base(name),
            key: literal_key(name),
            registry,
            config,
            bound,
            exit: Exit::default(),
            sets_by_name: None,
            vouches: false,
            helped: false,
            caught: CaughtScripts::default(),
            seen_at: None,
            bound_at: None,
            definitions: Vec::new(),
            loops: Loops::default(),
            skips: None,
            imports: None,
        }
    }

    pub(super) const fn with_loops_that_run(mut self, run: bool) -> Self {
        self.loops.run = run;
        self
    }

    pub(super) const fn without(mut self, skips: &'a dyn Fn(Span) -> bool) -> Self {
        self.skips = Some(skips);
        self
    }

    pub(super) const fn with_imports(mut self, from: Option<&'a ShippedCommands<'a>>) -> Self {
        self.imports = from;
        self
    }

    /// The commands of `script`, an imported one under its full name.
    fn commands(&self, script: &str) -> Vec<SegmentedCommand> {
        let mut commands = commands(script, self.config);
        if let Some(imports) = self.imports {
            for command in &mut commands {
                if let Some(head) = command.texts.first_mut()
                    && self.registry.get(without_leading_colons(head)).is_none()
                    && let Some(spec) = imports.spec(head)
                {
                    spec.name.clone_into(head);
                }
            }
        }
        commands
    }

    pub(super) const fn with_procedures(mut self, sets: &'a SetsVariable<'a>) -> Self {
        self.sets_by_name = Some(sets);
        self
    }

    /// Whether `name` may be the variable, or all of its array.
    fn is_ours(&self, name: &str) -> bool {
        variable_base(name) == self.base
            && self
                .key
                .zip(literal_key(name))
                .is_none_or(|(key, other)| key == other)
    }

    pub(super) const fn vouching(mut self) -> Self {
        self.vouches = true;
        self
    }

    /// The first read of the value in `script`, at `at`, while it is not set.
    pub(super) fn first_unset(&mut self, script: &str, at: u32) -> Option<Span> {
        self.in_script(script, at, 0)
    }

    /// Runs `script` to its end, for what it leaves set.
    pub(super) fn run(&mut self, script: &str) {
        for command in self.commands(script) {
            self.in_command(&command, script, 0, 0);
        }
    }

    pub(super) const fn is_bound(&self) -> bool {
        self.bound
    }

    /// Whether a caught call that sets the variable by name, or a template, set it.
    pub(super) const fn was_helped(&self) -> bool {
        self.helped
    }

    /// Whether the first pass of a loop settled a condition.
    pub(super) const fn took_a_first_pass(&self) -> bool {
        self.loops.settled.get()
    }

    /// Whether only what may have done nothing set the variable.
    pub(super) const fn is_set_only_perhaps(&self) -> bool {
        self.caught.set
    }

    /// Whether the walk came to nothing about the variable ahead of `read`.
    pub(super) fn knows_nothing_before(&self, read: Span) -> bool {
        let known = [self.seen_at, self.bound_at].into_iter().flatten().min();
        known.is_none_or(|at| read.end() <= at)
            && !self
                .definitions
                .iter()
                .any(|call| call.start() <= read.start() && read.start() < call.end())
    }

    /// Where the command that leaves the outermost script ends.
    pub(super) const fn left_after(&self) -> Option<u32> {
        self.exit.after
    }

    /// Runs what `word` substitutes, for what it leaves set.
    pub(super) fn follow(&mut self, word: &str, at: u32) {
        self.in_word(word, at, 0);
    }

    fn in_script(&mut self, script: &str, at: u32, depth: u32) -> Option<Span> {
        self.exit.script = false;
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            return None;
        }
        let mut first = true;
        for command in self.commands(script) {
            self.exit.command = false;
            self.note_definition(&command, at);
            let read = self.in_command(&command, script, at, depth);
            if self.bound {
                self.bound_at.get_or_insert(at + command.span.start());
            } else if depth == 0 {
                self.bound_at = None;
            }
            self.exit.script = std::mem::take(&mut self.exit.command);
            if !self.exit.script
                && let Some(how) = Departure::of(&command, first, self.registry)
            {
                self.exit.script = true;
                self.exit.how = how;
                let unset = !self.bound && self.caught.depth == 0;
                self.loops.cut_short |= unset && how.starts_the_next_pass();
                self.loops.broken |= unset && how.leaves_the_loop();
            }
            first = false;
            if read.is_some() || self.exit.script {
                if self.exit.script && depth == 0 {
                    self.exit.after = Some(at.saturating_add(command.span.end()));
                }
                return read;
            }
        }
        None
    }

    fn shape(&self, head: &str, words: &[&str]) -> CallShape {
        let plan = self.registry.clause_plan(head, words);
        let clauses = || plan.iter().flat_map(|plan| &plan.clauses);
        let timings: Vec<_> = clauses()
            .filter_map(|clause| Some((clause.operand(ArgRole::Body)?, clause.timing)))
            .collect();
        let rules = WordValueRules::from_config(&self.config);
        let lists = |names: &str| {
            names.starts_with(['$', '['])
                || rules
                    .split_list_tolerant(names)
                    .iter()
                    .any(|name| name == self.base)
        };
        let lengths: Vec<_> = clauses()
            .filter(|clause| clause.operand(ArgRole::LoopVarList).is_some())
            .filter_map(|clause| words.get(clause.operand(ArgRole::Value)?))
            .map(|list| rules.split_list_tolerant(list).len())
            .collect();
        let first_pass = clauses()
            .filter_map(|clause| {
                let names = words.get(clause.operand(ArgRole::LoopVarList)?)?;
                let values = words.get(clause.operand(ArgRole::Value)?)?;
                let literal = |text: &str| !text.contains(['$', '[', '\\']);
                (literal(names) && literal(values)).then_some((names, values))
            })
            .flat_map(|(names, values)| {
                let names = rules.split_list_tolerant(names).into_iter();
                names.map(Cow::into_owned).zip(
                    rules
                        .split_list_tolerant(values)
                        .into_iter()
                        .map(Cow::into_owned),
                )
            })
            .collect();
        CallShape {
            first_pass,
            next: timings
                .iter()
                .filter(|(_, timing)| *timing == ClauseTiming::LoopFixture(LoopPhase::Next))
                .map(|(index, _)| *index)
                .min(),
            loops_over: self
                .registry
                .arg_indices_for_role(head, words, ArgRole::LoopVarList)
                .into_iter()
                .filter_map(|index| words.get(index))
                .any(|names| lists(names)),
            handles: clauses()
                .filter(|clause| clause.timing == ClauseTiming::Selected)
                .filter_map(|clause| words.get(clause.operand(ArgRole::LoopVarList)?))
                .any(|names| lists(names)),
            iterates: (!lengths.is_empty()).then(|| lengths.iter().any(|&length| length > 0)),
            scripts: scripts_in_frame(self.registry, head, words),
            expressions: self
                .registry
                .arg_indices_for_role(head, words, ArgRole::Expr),
            handlers: plan
                .iter()
                .flat_map(|plan| handled_codes(plan, words, self.registry))
                .collect(),
            timings,
        }
    }

    fn in_command(
        &mut self,
        command: &SegmentedCommand,
        script: &str,
        at: u32,
        depth: u32,
    ) -> Option<Span> {
        let (head, args) = command.texts.split_first()?;
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        self.caught.set |= !self.bound
            && always_runs_an_arm(head, &words, self.registry) == Some(false)
            && self.keeps_the_match(head, &words);
        let mut call = CallWalk::new(head, &words, self.shape(head, &words));
        for word in call.shape.order(command.argv.len()) {
            let token = command.argv.get(word)?;
            let text = command.texts.get(word)?;
            let start = token.span.start() as usize;
            let raw = raw_word(command, word, script)?;
            let argument = word.checked_sub(1);
            let is = |roles: &[usize]| argument.is_some_and(|index| roles.contains(&index));
            let content = u32::try_from(start + raw.find(text.as_str()).unwrap_or(0)).ok()?;
            let last = word + 1 == command.argv.len();
            // `if {$x} continue` runs its last word as a script.
            let is_bare_script = !raw.contains(['$', '[', '\\'])
                && argument.is_some_and(|index| call.shape.timing(index).is_some());
            let read = if token.kind != TokenType::Str && !is_bare_script {
                let read = self.in_word(raw, at + token.span.start(), depth);
                if self.exit.command {
                    return read;
                }
                let case = self.registry.get(head).and_then(|spec| spec.case_list);
                let runs = is(&call.shape.scripts) || last && case.is_some();
                self.bound |= runs && self.computed_script_sets(raw, &words);
                if is(&call.shape.expressions) {
                    call.constants.last = self.constant(text);
                }
                read
            } else if let Some(case) = self.case_list(head, &words, argument) {
                self.in_case_list(&case, text, at + content, depth)
            } else if is(&call.shape.scripts) {
                self.in_script_word(&mut call, argument?, text, (at + content, depth))
            } else if is(&call.shape.expressions) {
                self.in_expression_word(&mut call, text, (at + content, depth))
            } else if argument.is_some_and(|index| self.is_namespace_script(head, &words, index)) {
                // What leaves the script leaves the one it is written in.
                let mut inner = Self::new(self.base, self.registry, self.config, true);
                inner.in_script(text, at + content, depth + 1);
                self.exit.command = inner.exit.script;
                self.exit.how = inner.exit.how;
                None
            } else if last && self.runs_template(head, &words) {
                let bound = self.bound;
                let read = self.in_word(text, at + content, depth);
                self.helped |= !bound && self.bound;
                read
            } else {
                None
            };
            if read.is_some() || self.exit.command {
                return read;
            }
        }
        if let Protected::LeftBy(how) = call.protected {
            self.exit.command = true;
            self.exit.how = how;
            return None;
        }
        self.bound = call.leaves_bound(self.bound);
        self.names(command, &words, script, at)
    }

    /// Runs argument `index` of `call`, the script `text`.
    fn in_script_word(
        &mut self,
        call: &mut CallWalk<'_>,
        index: usize,
        text: &str,
        (at, depth): (u32, u32),
    ) -> Option<Span> {
        let timing = call.shape.timing(index);
        let conditional = call.conditional;
        let handles = call.protected == Protected::HandledBy(index);
        let runs = call.constants.run(timing, conditional, call.shape.iterates);
        call.conditional = false;
        let skipped = self
            .skips
            .is_some_and(|skips| skips(authored_span(at, 0, text.len())));
        if !runs || skipped || timing == Some(ClauseTiming::Selected) && call.passes_by(index) {
            return None;
        }
        let outside = self.bound;
        self.bound |= if conditional {
            call.answer.met
        } else {
            call.answer.refused
        };
        self.bound |= call.shape.next == Some(index) && call.passed;
        self.bound |= call.shape.names_in(timing);
        let caught = u32::from(timing == Some(ClauseTiming::Protected));
        self.caught.depth += caught;
        let outer_cut = (self.loops.cut_short, self.loops.broken);
        if timing == Some(ClauseTiming::PerIteration) {
            (self.loops.cut_short, self.loops.broken) = (false, false);
        }
        let read =
            if timing == Some(ClauseTiming::PerIteration) && !call.shape.first_pass.is_empty() {
                self.in_first_pass(&call.shape.first_pass, text, (at, depth))
            } else {
                self.in_script(text, at, depth + 1)
            };
        self.caught.depth -= caught;
        if read.is_some() {
            return read;
        }
        if self.exit.script {
            self.exit.command = call.leaves_with(index, timing, self.exit.how, self.registry);
            if self.exit.command {
                return None;
            }
        }
        match timing {
            None | Some(ClauseTiming::Always) => {}
            _ if handles => {}
            Some(ClauseTiming::Selected) => {
                if !self.exit.script {
                    call.arms = Some(call.arms.unwrap_or(true) && self.bound);
                }
                call.answer.refused |= !conditional && call.shape.handlers.is_empty();
                self.bound = outside;
            }
            Some(ClauseTiming::PerIteration) => {
                // Of a loop over a literal list, the text also says how it ends.
                let cut_short =
                    self.loops.cut_short || self.loops.broken && !call.shape.first_pass.is_empty();
                (self.loops.cut_short, self.loops.broken) = outer_cut;
                call.passed = self.bound;
                self.bound &= outside || !cut_short && self.taken_to_run(call);
            }
            Some(ClauseTiming::Protected)
                if self.only_unsets(text) || call.protected != Protected::MayGoOn => {}
            _ => {
                self.caught.set |=
                    timing == Some(ClauseTiming::Protected) && self.bound && !outside;
                self.bound |= outside;
            }
        }
        None
    }

    /// Whether the loop `call` is taken to run its body.
    fn taken_to_run(&self, call: &CallWalk<'_>) -> bool {
        self.loops.run && !call.answer.asked || call.shape.iterates == Some(true)
    }

    /// Runs the loop body `text` as its first pass does, given what the loop's
    /// variables hold then, and again where another pass may go another way.
    fn in_first_pass(
        &mut self,
        values: &[(String, String)],
        text: &str,
        (at, depth): (u32, u32),
    ) -> Option<Span> {
        let written = set_names(text, self.registry, self.config);
        if values.iter().any(|(name, _)| written.contains(name)) {
            return self.in_script(text, at, depth + 1);
        }
        let outer = self.loops.first_pass.len();
        let settled = self.loops.settled.replace(false);
        self.loops.first_pass.extend_from_slice(values);
        let read = self.in_script(text, at, depth + 1);
        self.loops.first_pass.truncate(outer);
        let decided = self.loops.settled.get();
        self.loops.settled.set(settled || decided);
        if read.is_some() || self.exit.script || !decided {
            return read;
        }
        self.in_script(text, at, depth + 1)
    }

    /// `condition` with what the loop variables hold on the first pass.
    fn on_first_pass<'t>(&self, condition: &'t str) -> Cow<'t, str> {
        let mut text = Cow::Borrowed(condition);
        if self.loops.first_pass.is_empty() {
            return text;
        }
        for (at, _) in condition.match_indices('$').rev() {
            let reference = tcl_lexer::scan_var_ref(condition.as_bytes(), at, self.config);
            if let Ok(Some(reference)) = reference
                && let Some((_, value)) = self
                    .loops
                    .first_pass
                    .iter()
                    .rfind(|(name, _)| name.as_bytes() == reference.name)
            {
                text.to_mut()
                    .replace_range(at..reference.next, &format!("{{{value}}}"));
            }
        }
        text
    }

    /// Reads the condition `text` of `call`.
    fn in_expression_word(
        &mut self,
        call: &mut CallWalk<'_>,
        text: &str,
        (at, depth): (u32, u32),
    ) -> Option<Span> {
        call.conditional = true;
        self.bound |= call.answer.refused;
        call.answer = self.conditions(text);
        call.constants.last = self.constant(text);
        let outside = self.bound;
        self.bound |= call.answer.asked;
        let read = self.in_word(text, at, depth);
        self.exit.command &= !text.contains(['&', '|', '?']);
        self.bound = outside || (self.bound && !call.answer.asked);
        read
    }

    /// Whether the call stores what its pattern matched in the variable.
    fn keeps_the_match(&self, head: &str, words: &[&str]) -> bool {
        let surface = self.registry.own_surface_query();
        self.registry
            .case_invocation(head, words, surface)
            .is_some_and(|(case, layout)| {
                words[..layout.subject_index.unwrap_or(0)]
                    .windows(2)
                    .any(|pair| {
                        case.value_options_require_regex.contains(&pair[0]) && self.is_ours(pair[1])
                    })
            })
    }

    /// The shape of the case list word `index` is, where a call has one.
    fn case_list(
        &mut self,
        head: &str,
        words: &[&str],
        index: Option<usize>,
    ) -> Option<CaseListSpec> {
        let surface = self.registry.own_surface_query();
        let (case, layout) = self.registry.case_invocation(head, words, surface)?;
        (layout.clause_list_index == index && index.is_some()).then_some(())?;
        self.bound |= self.keeps_the_match(head, words);
        Some(case)
    }

    /// The scripts of a case list, one of which runs.
    fn in_case_list(
        &mut self,
        case: &CaseListSpec,
        list: &str,
        at: u32,
        depth: u32,
    ) -> Option<Span> {
        let outside = self.bound;
        // Whether an arm runs whatever the subject, and each that goes on sets it.
        let (mut settled, mut sets, mut goes_on) = (false, true, false);
        for clause in split_case_list(list, &case.shape()) {
            let (Some(pattern), Some(body)) = (clause.pattern, clause.body) else {
                continue;
            };
            let pattern = list.get(pattern.content_range())?;
            settled &= !case.keyword_patterns_require_final;
            settled |= case.exhaustive_keyword_patterns.contains(&pattern);
            let script = list.get(body.content_range())?;
            if case.fallthrough_body == Some(script) {
                continue;
            }
            let start = u32::try_from(body.content_range().start).ok()?;
            let read = self.in_script(script, at + start, depth + 1);
            if read.is_some() {
                return read;
            }
            if !self.exit.script {
                goes_on = true;
                sets &= self.bound;
            }
            self.bound = outside;
        }
        self.exit.command = settled && !goes_on;
        self.bound = outside || settled && goes_on && sets;
        None
    }

    /// Whether all `script` does is destroy the variable, which leaves none
    /// whether it succeeds or not.
    fn only_unsets(&self, script: &str) -> bool {
        let commands = commands(script, self.config);
        let [command] = commands.as_slice() else {
            return false;
        };
        let Some((head, args)) = command.texts.split_first() else {
            return false;
        };
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        let targets = self
            .registry
            .arg_indices_for_role(head, &words, ArgRole::VarWrite);
        self.registry
            .call_traits(head, &words)
            .contains(Traits::DESTROYS_VARIABLE)
            && matches!(targets[..], [target] if words.get(target) == Some(&self.base))
    }

    /// Whether a script not written in braces may set the variable: one built
    /// as a list, or given in several words, only where a word names it.
    fn computed_script_sets(&self, raw: &str, words: &[&str]) -> bool {
        let named = |text: &str| {
            text.split(|c: char| !c.is_alphanumeric() && c != '_')
                .any(|word| word == self.base)
        };
        let inner = commands(raw.strip_prefix('[').unwrap_or_default(), self.config);
        let is_list = inner.first().is_some_and(|inner| {
            inner.texts.split_first().is_some_and(|(head, args)| {
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                self.registry
                    .call_traits(head, &args)
                    .contains(Traits::BUILDS_COMMAND_PREFIX)
            })
        });
        if is_list {
            named(raw)
        } else {
            raw.contains(['$', '[']) || words.iter().any(|word| named(word))
        }
    }

    /// Whether the call substitutes both the commands and the variables of
    /// its last word.
    fn runs_template(&self, head: &str, words: &[&str]) -> bool {
        self.registry
            .call_traits(head, words)
            .contains(Traits::PERFORMS_SUBSTITUTION)
            && self
                .registry
                .substitutions_performed(head, words)
                .is_some_and(|kinds| kinds.commands && kinds.variables)
    }

    /// Whether word `index` is a script the call runs in a namespace.
    fn is_namespace_script(&self, head: &str, words: &[&str], index: usize) -> bool {
        self.registry
            .call_traits(head, words)
            .contains(Traits::DECLARES_NAMESPACE)
            && self
                .registry
                .arg_indices_for_role(head, words, ArgRole::Body)
                .contains(&index)
    }

    fn note_definition(&mut self, command: &SegmentedCommand, at: u32) {
        let words: Vec<&str> = command.texts.iter().map(String::as_str).collect();
        if let Some((head, words)) = words.split_first()
            && defines_a_procedure(self.registry, head, words)
        {
            let (start, end) = (command.span.start(), command.span.end());
            self.definitions.push(Span::new(at + start, at + end));
        }
    }

    fn dispatches_on_the_object(&self, head: &str) -> bool {
        self.registry.method_dispatch_keyword(head) == Some(MethodDispatchKind::SelfDispatch)
    }

    /// What a call of a command the registry does not ship does to the variable.
    fn setting(&self, head: &str, naming: Naming) -> Setting {
        match self.sets_by_name {
            Some(sets)
                if self.registry.get(without_leading_colons(head)).is_none()
                    || self.dispatches_on_the_object(head) =>
            {
                sets(head, naming)
            }
            _ => Setting::No,
        }
    }

    /// What the call does with the words that name the variable.
    fn names(
        &mut self,
        command: &SegmentedCommand,
        words: &[&str],
        script: &str,
        at: u32,
    ) -> Option<Span> {
        let head = command.texts.first()?;
        let traits = self.registry.call_traits(head, words);
        // A sourced file runs where the call stands, and may set any name.
        self.bound |= traits.contains(Traits::SOURCES_FILE);
        // `variable ::a::x ::b::y` gives `x` a value and links no `y`.
        let links = self
            .registry
            .arg_indices_for_role(head, words, ArgRole::VarWrite);
        self.bound |= traits.contains(Traits::CREATES_SCOPE_ALIAS)
            && words.iter().enumerate().any(|(index, word)| {
                is_qualified(word.as_bytes())
                    && key_tail(word) == self.base
                    && (links.is_empty() || links.contains(&index))
            });
        let named: Vec<usize> = (0..words.len())
            .filter(|index| self.is_ours(words[*index]))
            .collect();
        // The words an expanded list supplies have no place the grammar knows.
        if command.expand_word.as_ref().is_some_and(|expand| {
            command.texts.iter().zip(expand).any(|(text, &expanded)| {
                expanded
                    && text
                        .split(|c: char| !c.is_alphanumeric() && c != '_')
                        .any(|word| word == self.base)
            })
        }) {
            self.bound = true;
            return None;
        }
        // A procedure defined here that names the global may be called to set it.
        self.bound |= self
            .registry
            .get(head)
            .is_some_and(|spec| spec.procedure_definition.is_some())
            && words
                .last()
                .is_some_and(|body| writes_global(body, self.base, self.registry, self.config, 0));
        let Some(&first) = named.first() else {
            // A helper may set each name of a list it is given.
            let rules = WordValueRules::from_config(&self.config);
            let listed = words.iter().any(|word| {
                rules
                    .split_list(word)
                    .is_ok_and(|names| names.iter().any(|name| name == self.base))
            });
            let naming = if listed { Naming::Listed } else { Naming::No };
            let setting = self.setting(head, naming);
            self.helped |= self.caught.depth > 0 && setting == Setting::ByName
                || setting == Setting::OutOfSight;
            self.bound |= setting != Setting::No;
            return None;
        };
        if traits.contains(Traits::DESTROYS_VARIABLE) {
            let whole =
                |index: &usize| split_element_ref(words[*index]).is_none() || self.key.is_some();
            self.bound &= !named.iter().any(whole);
            return None;
        }
        let rewrites = self
            .registry
            .needs_its_target_set(head, words)
            .then_some(ArgRole::VarWrite);
        let read = [ArgRole::VarRead, ArgRole::VarCell]
            .into_iter()
            .chain(rewrites)
            .flat_map(|role| self.registry.arg_indices_for_role(head, words, role))
            .find(|index| named.contains(index))
            // A call with the wrong number of words fails before it reads.
            .filter(|_| {
                let most = self.registry.get(head).map(|spec| spec.arity.max);
                most.is_none_or(|most| words.len() <= usize::from(most))
            });
        let source = script.get(
            command.argv.first()?.span.start() as usize..command.argv.last()?.span.end() as usize,
        )?;
        let asks = QueryReading::for_authored_text(self.registry, self.config)
            .in_text(&format!("[{source}]"))
            .is_some();
        if asks {
            return None;
        }
        let writes = self
            .registry
            .arg_indices_for_role(head, words, ArgRole::VarWrite)
            .into_iter()
            .any(|index| named.contains(&index));
        let bound = self.bound;
        let shipped = self.registry.get(without_leading_colons(head)).is_some();
        let setting = self.setting(head, Naming::Word);
        let helped = setting != Setting::No;
        self.helped |= self.caught.depth > 0 && helped || setting == Setting::OutOfSight;
        self.bound |= writes || traits.contains(Traits::CREATES_SCOPE_ALIAS) || helped;
        // A list that holds the name neither reads nor sets it.
        let uses = shipped && !traits.contains(Traits::BUILDS_COMMAND_PREFIX);
        let index = read.or_else(|| (self.vouches && uses && !self.bound).then_some(first))?;
        (!bound && (!writes || read.is_some())).then(|| {
            let token = command.argv[index + 1];
            authored_span(at, token.span.start() as usize, words[index].len())
        })
    }

    fn constant(&self, condition: &str) -> Option<bool> {
        let first = self.on_first_pass(condition);
        let expr = tcl_expr::expr::parser::parse_expr_for_profile(&first, self.registry.profile());
        let policy = tcl_values::expr::FoldPolicy::from_registry(self.registry);
        let constant = tcl_values::expr::constant_condition(&expr, policy);
        if constant.is_some() && matches!(first, Cow::Owned(_)) {
            self.loops.settled.set(true);
        }
        constant
    }

    /// What `condition` says of the variable.
    fn conditions(&self, condition: &str) -> Answer {
        let expr =
            tcl_expr::expr::parser::parse_expr_for_profile(condition, self.registry.profile());
        let queries = QueryReading::for_authored_text(self.registry, self.config);
        let mut asks = false;
        let mut known = |edge: bool| {
            let mut atoms = Vec::new();
            bound_atoms(&expr, edge, &mut atoms, 0);
            atoms.into_iter().any(|(atom, value)| {
                queries.in_expr(atom).is_some_and(|query| {
                    let ours = self.is_ours(&query.var);
                    asks |= ours;
                    ours && value != query.negated
                })
            })
        };
        let met = known(true);
        let refused = known(false);
        // As the condition of a `?:`, a question settles only part of the text.
        asks |= expr.command_texts().iter().any(|text| {
            queries
                .in_text(text)
                .is_some_and(|query| self.is_ours(&query.var))
        });
        Answer {
            met,
            refused,
            asked: asks,
        }
    }

    fn in_word(&mut self, word: &str, at: u32, depth: u32) -> Option<Span> {
        let tokens = tcl_lexer::Lexer::with_config(word, self.config)
            .tokenise_all()
            .ok()?;
        tokens.iter().find_map(|token| {
            let start = token.span.start() as usize;
            if token.kind == TokenType::Var
                && let Some(text) = word.get(start..token.span.end() as usize)
                && let Some((_, key)) = text.split_once('(')
                && key.contains('[')
            {
                let at = at + token.span.end() - u32::try_from(key.len()).ok()?;
                let read = self.in_word(key.strip_suffix(')').unwrap_or(key), at, depth + 1);
                if read.is_some() || self.exit.command {
                    return read;
                }
            }
            match token.kind {
                TokenType::Var => {
                    let reference = tcl_lexer::scan_var_ref(word.as_bytes(), start, self.config)
                        .ok()
                        .flatten()?;
                    let reads = self.is_ours(std::str::from_utf8(reference.name).ok()?);
                    if reads {
                        self.seen_at.get_or_insert(at + token.span.start());
                    }
                    (reads && !self.bound).then(|| authored_span(at, start, reference.next - start))
                }
                TokenType::Cmd => {
                    let inner = start + usize::from(token.content_offset);
                    let read = self.in_script(
                        word.get(inner..token.span.end() as usize)?,
                        at + u32::try_from(inner).ok()?,
                        depth + 1,
                    );
                    self.exit.command |= self.exit.script;
                    read
                }
                _ => None,
            }
        })
    }
}

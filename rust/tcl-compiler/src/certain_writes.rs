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

//! The names that a script may write and may also leave as they were.
//!
//! A `[…]` in a statement's words may hold an `if`, a `switch` or a loop, whose
//! body need not run, or a command that writes on success alone.
//! [`skipped_writes`] tells those writes from the ones that always happen.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use tcl_registry::value_transfer::{BindingKind, Existence};
use tcl_registry::{CommandRegistry, InterpreterScope, ScriptTiming, Traits};

use crate::command_binding::ReboundBuiltins;
use crate::depth_guard::MAX_BRACKET_TEXT_DEPTH;
use crate::expr_ast::ExprNode;
use crate::interprocedural::{CallTransfer, ModuleProcedures};
use crate::ir::{ForeachIterator, IfClause, Script, Statement, SwitchArm, SwitchMode};
use crate::ir_helpers::{CommandWord, WordStep, expression_word_steps, statement_word_steps};
use crate::sccp::FoldTrust;
use crate::value_transfer::ExistenceStep;

type Names = BTreeSet<String>;

/// What a script has written where it ends.
#[derive(Default)]
struct Outcome {
    /// Where it completes, or as far as it gets where it never does.
    names: Names,
    /// The names that a path to there may unset.
    unset: Names,
    /// Where it leaves early (`break`, `return`), when some path does.
    left: Option<Names>,
    /// It never completes normally.
    stops: bool,
}

impl Outcome {
    /// Run `next` after this.
    fn then(&mut self, next: Self) {
        let written = &self.names;
        let left = next
            .left
            .map(|names| names.union(written).cloned().collect());
        self.left = both(self.left.take(), left);
        self.names.retain(|name| !next.unset.contains(name));
        self.names.extend(next.names);
        self.unset.extend(next.unset);
        self.stops = next.stops;
    }

    /// What is written however it ends.
    fn anyhow(self) -> Names {
        let ends = if self.stops {
            None
        } else {
            Some(self.names.clone())
        };
        both(ends, self.left).unwrap_or(self.names)
    }
}

/// The names in both, of the two that there are.
fn both(one: Option<Names>, other: Option<Names>) -> Option<Names> {
    match (one, other) {
        (Some(one), Some(other)) => Some(one.intersection(&other).cloned().collect()),
        (one, other) => one.or(other),
    }
}

/// The procedures that a function's scripts may call.
#[derive(Clone, Copy)]
pub(crate) struct Callees<'a> {
    pub(crate) module: Option<&'a ModuleProcedures<'a>>,
    /// The calling function.
    pub(crate) caller: &'a crate::cfg::Function,
}

impl Callees<'_> {
    /// The variables that `words` name for a procedure with a summary.
    pub(crate) fn places(self, words: &[CommandWord]) -> Vec<String> {
        let Some((command, words)) = words.split_first() else {
            return Vec::new();
        };
        let words: Vec<_> = words.iter().map(CommandWord::literal).collect();
        let steps = command.literal().map(|command| self.steps(command, &words));
        steps.into_iter().flatten().map(|(name, _)| name).collect()
    }

    /// What a call does to the variables that its arguments name, where it is
    /// one of a procedure with a summary.
    fn steps(self, command: &str, words: &[Option<&str>]) -> Vec<(String, ExistenceStep)> {
        let transfer = self.module.and_then(|module| {
            let callee = module.resolve(command, &self.caller.name, FoldTrust::ObservedBindings)?;
            module.call_transfer(&callee, words)
        });
        match transfer {
            Some(CallTransfer::Places(places)) => places,
            _ => Vec::new(),
        }
    }
}

/// How sure it is that a script leaves a name that it may write as it was.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Skipped {
    Possibly,
    Certainly,
}

/// The names that the scripts among `steps` may write and may also leave as
/// they were. A command that may be a replaced builtin is taken to write
/// nothing.
pub(crate) fn skipped_writes(
    steps: &[WordStep],
    rebound: &ReboundBuiltins,
    callees: Callees<'_>,
    registry: &CommandRegistry,
) -> BTreeMap<String, Skipped> {
    let mut written = Names::new();
    let mut called = Names::new();
    for text in scripts(steps) {
        let script = format!("[{text}]");
        let embedded = crate::ir_helpers::text_command_substitutions(&script, registry);
        let commands = embedded.all_commands();
        written.extend(
            crate::ir_helpers::variable_write_effects_from_commands(commands, registry).names,
        );
        called.extend(
            embedded
                .all_commands()
                .flat_map(|words| callees.places(words)),
        );
    }
    let written = with_arrays(written);
    let walk = Walk {
        registry,
        rebound,
        callees,
        source: "",
        depth: 0,
    };
    let walked = walk.steps(steps);
    let certain = with_arrays(walked.names);
    let mut skipped: BTreeMap<String, Skipped> = written
        .union(&called)
        .filter(|name| !certain.contains(*name))
        .map(|name| (name.clone(), Skipped::Possibly))
        .collect();
    if !scripts(steps).any(|text| rebound.may_be_named_in(text)) {
        let uncalled = written.difference(&called);
        for (name, fact) in solved_writes(steps, uncalled, (callees.caller, registry)) {
            match fact {
                Existence::Bound(_) => {
                    skipped.remove(&name);
                }
                Existence::Unbound => {
                    skipped.insert(name, Skipped::Certainly);
                }
                // The scripts do not complete.
                Existence::Pending if !walked.unset.contains(&name) => {
                    skipped.remove(&name);
                }
                Existence::Pending | Existence::MayBound => {}
            }
        }
    }
    skipped
}

/// Whether `place`, unset before, is set after `script` in the frame of
/// `caller`; `Pending` where the script never completes.
pub(crate) fn existence_after(
    script: &str,
    place: &str,
    caller: (&crate::cfg::Function, &CommandRegistry),
) -> Existence {
    let places = HashMap::from([(place.to_owned(), Existence::Unbound)]);
    let solved = solve(script, &places, caller);
    solved
        .first()
        .map_or(Existence::MayBound, |(_, fact)| *fact)
}

/// Whether each of `names` is set after the scripts of `steps`, where none was
/// before: what the values in the scripts prove.
fn solved_writes<'n>(
    steps: &[WordStep],
    names: impl Iterator<Item = &'n String>,
    (caller, registry): (&crate::cfg::Function, &CommandRegistry),
) -> HashMap<String, Existence> {
    let mut places: HashMap<String, Existence> = names
        .filter(|name| !name.contains(['{', '}', '\\', '(']))
        .map(|name| (name.clone(), Existence::Unbound))
        .collect();
    for step in steps {
        let WordStep::Script { text, may_skip } = step else {
            continue;
        };
        let ended = places.values().any(|&fact| fact == Existence::Pending);
        if places.is_empty() || ended {
            break;
        }
        for (name, after) in solve(text, &places, (caller, registry)) {
            let after = match places.get(&name).copied() {
                Some(before) if *may_skip && after == Existence::Pending => before,
                Some(before) if *may_skip && after != before => Existence::MayBound,
                _ => after,
            };
            places.insert(name, after);
        }
    }
    places
}

/// What each of `places` is after `text`, from what it is before: `Pending`
/// where `text` never completes.
fn solve(
    text: &str,
    places: &HashMap<String, Existence>,
    (caller, registry): (&crate::cfg::Function, &CommandRegistry),
) -> Vec<(String, Existence)> {
    let dialect = registry.profile();
    let config = tcl_lexer::LexerConfig::for_profile(dialect);
    let reads: Vec<String> = places.keys().map(|name| format!("${{{name}}}")).collect();
    let source = format!("{text}\n\nlist {}", reads.join(" "));
    let module = crate::lowering::lower_to_ir_with_dialect(&source, registry, config, dialect);
    let mut cfg =
        crate::cfg_builder::build_cfg_with_registry_and_config(&module, false, registry, config)
            .top_level;
    crate::taint::run_in_frame_of(&mut cfg, caller);
    let each = |fact| {
        let names = places.keys();
        names.map(|name| (name.clone(), fact)).collect()
    };
    if crate::ssa::is_complexity_guarded(&cfg) {
        return each(Existence::MayBound);
    }
    let ssa = crate::ssa::build_ssa_for_entry(&cfg, registry, config, None);
    let mutations = crate::command_binding::scan_module_command_mutations(&module, registry);
    let solved = crate::taint::solve_constants(
        (&module, &mutations),
        (&cfg, &ssa),
        &(HashMap::new(), places.clone()),
        registry,
        config,
    );
    let end = u32::try_from(text.len() + 2).unwrap_or(u32::MAX);
    let last = ssa.blocks.iter().find_map(|(&block, found)| {
        let mut statements = found.statements.iter();
        let at = statements.position(|at| at.statement.span().start() == end)?;
        Some((block, at))
    });
    let Some((block, at)) = last else {
        return each(Existence::MayBound);
    };
    if !solved.executable_blocks.contains(&block) {
        return each(Existence::Pending);
    }
    places
        .keys()
        .map(|name| {
            let fact = ssa
                .var_symbol(name)
                .and_then(|symbol| solved.existence_before(block, at, symbol));
            (name.clone(), fact.unwrap_or(Existence::MayBound))
        })
        .collect()
}

fn scripts(steps: &[WordStep]) -> impl Iterator<Item = &str> {
    steps.iter().filter_map(WordStep::script)
}

/// A write of an element is one of its array too.
fn with_arrays(mut names: Names) -> Names {
    let arrays = names.iter().filter_map(|name| name.split_once('('));
    let arrays: Vec<String> = arrays.map(|(array, _)| array.to_owned()).collect();
    names.extend(arrays);
    names
}

#[derive(Clone, Copy)]
struct Walk<'a> {
    registry: &'a CommandRegistry,
    rebound: &'a ReboundBuiltins,
    callees: Callees<'a>,
    /// The text the spans of the statements are of.
    source: &'a str,
    depth: u32,
}

impl Walk<'_> {
    fn steps(self, steps: &[WordStep]) -> Outcome {
        let mut outcome = Outcome::default();
        for step in steps {
            if let WordStep::Script {
                text,
                may_skip: false,
            } = step
            {
                outcome.then(self.text(text));
            }
        }
        outcome
    }

    fn text(self, text: &str) -> Outcome {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(self.depth) {
            return Outcome::default();
        }
        let dialect = self.registry.profile();
        let config = tcl_lexer::LexerConfig::for_profile(dialect);
        let module =
            crate::lowering::lower_to_ir_with_dialect(text, self.registry, config, dialect);
        let inner = Walk {
            source: text,
            depth: self.depth + 1,
            ..self
        };
        inner.script(&module.top_level)
    }

    fn script(self, script: &Script) -> Outcome {
        let mut outcome = Outcome::default();
        for statement in &script.statements {
            outcome.then(self.statement(statement));
            if outcome.stops {
                break;
            }
        }
        outcome
    }

    fn condition(self, condition: &ExprNode) -> (Outcome, Option<bool>) {
        let policy = crate::tcl_expr_eval::FoldPolicy::from_registry(self.registry);
        (
            self.steps(&expression_word_steps(condition, self.registry)),
            crate::tcl_expr_eval::constant_condition(condition, policy),
        )
    }

    /// Whether the statement's first word names a replaced builtin.
    fn is_replaced(self, statement: &Statement) -> bool {
        let start = statement.span().start() as usize;
        self.source
            .get(start..)
            .and_then(|text| text.split(|c: char| c.is_whitespace() || c == ';').next())
            .is_some_and(|head| self.rebound.names(head))
    }

    /// What a command that is no known builtin does: its words are evaluated,
    /// and a script or a condition in braces may not run.
    fn unknown(self, statement: &Statement) -> Outcome {
        match statement {
            Statement::Call { .. }
            | Statement::Barrier { .. }
            | Statement::AssignValue { .. }
            | Statement::Incr { .. }
            | Statement::Return { .. } => {
                self.steps(&statement_word_steps(statement, self.registry))
            }
            _ => Outcome::default(),
        }
    }

    fn statement(self, statement: &Statement) -> Outcome {
        if self.is_replaced(statement) {
            return self.unknown(statement);
        }
        match statement {
            Statement::If {
                clauses, else_body, ..
            } => self.branches(clauses, else_body.as_ref()),
            Statement::Switch {
                subject,
                arms,
                default_body,
                mode,
                nocase,
                ..
            } => {
                let mut outcome = self.steps(&statement_word_steps(statement, self.registry));
                let exact = *mode == SwitchMode::Exact && !nocase;
                outcome.then(any_of(match literal_arm(subject, arms, exact) {
                    Some(body) => vec![self.script(body)],
                    None => arms
                        .iter()
                        .filter_map(|arm| arm.body.as_ref())
                        .map(|body| self.script(body))
                        .chain([default_body
                            .as_ref()
                            .map_or_default(|body| self.script(body))])
                        .collect(),
                }));
                outcome
            }
            Statement::Foreach {
                iterators, body, ..
            } => {
                let mut outcome = self.steps(&statement_word_steps(statement, self.registry));
                if iterators.iter().any(runs_once) {
                    let vars = iterators.iter().flat_map(|group| &group.vars);
                    outcome.names.extend(vars.cloned());
                    outcome.names.extend(self.script(body).anyhow());
                }
                outcome
            }
            Statement::While {
                condition, body, ..
            } => self.repeated(condition, body),
            Statement::For {
                init,
                condition,
                body,
                ..
            } => {
                let mut outcome = self.script(init);
                outcome.then(self.repeated(condition, body));
                outcome
            }
            Statement::Catch {
                body,
                result_var,
                options_var,
                ..
            } => {
                let mut names = self.script(body).anyhow();
                names.extend(result_var.iter().chain(options_var).cloned());
                Outcome {
                    names,
                    ..Outcome::default()
                }
            }
            Statement::Try {
                body,
                handlers,
                finally_body,
                ..
            } => {
                let bodies = std::iter::once(body).chain(handlers.iter().map(|on| &on.body));
                let mut outcome = any_of(bodies.map(|body| self.script(body)).collect());
                if let Some(body) = finally_body {
                    outcome.then(self.script(body));
                }
                outcome
            }
            Statement::Block { body, .. }
            | Statement::UpFrame {
                frame_shift: 0,
                absolute: false,
                body,
                ..
            } => self.script(body),
            Statement::UpFrame { .. } => Outcome::default(),
            _ => self.command(statement),
        }
    }

    fn branches(self, clauses: &[IfClause], else_body: Option<&Script>) -> Outcome {
        let mut arms = Vec::new();
        let mut tests = Outcome::default();
        for clause in clauses {
            let (test, truth) = self.condition(&clause.condition);
            tests.then(test);
            if truth == Some(false) {
                continue;
            }
            let mut arm = Outcome {
                names: tests.names.clone(),
                ..Outcome::default()
            };
            arm.then(self.script(&clause.body));
            arms.push(arm);
            if truth == Some(true) {
                return any_of(arms);
            }
        }
        if let Some(body) = else_body {
            tests.then(self.script(body));
        }
        arms.push(tests);
        any_of(arms)
    }

    /// The first pass of a loop, where its condition is constant.
    fn repeated(self, condition: &ExprNode, body: &Script) -> Outcome {
        let (mut outcome, truth) = self.condition(condition);
        if truth == Some(true) {
            let body = self.script(body);
            outcome.names.extend(body.left.unwrap_or(body.names));
        }
        outcome
    }

    /// What the command itself does to the names it writes.
    fn own_writes(self, statement: &Statement) -> Outcome {
        let mut names: Names = crate::ssa::defs_of_with_registry(statement, Some(self.registry))
            .into_iter()
            .collect();
        let Statement::Call { args, tokens, .. } = statement else {
            return Outcome {
                names,
                ..Outcome::default()
            };
        };
        let command = statement.canonical_command_or_source();
        let texts: Vec<&str> = args.iter().map(String::as_str).collect();
        let traits =
            self.registry
                .invocation_traits(command, &texts, self.registry.own_surface_query());
        if traits.contains(Traits::DESTROYS_VARIABLE) {
            return Outcome {
                unset: args.iter().cloned().collect(),
                ..Outcome::default()
            };
        }
        let mut unset = Names::new();
        if traits.intersects(Traits::CONDITIONAL_VARIABLE_WRITE | Traits::READS_BEFORE_WRITE) {
            let places = names.iter().map(|name| (name.clone(), Existence::Unbound));
            let solved = solve(
                self.source_of(statement),
                &places.collect(),
                (self.callees.caller, self.registry),
            );
            for (name, fact) in solved {
                if !matches!(fact, Existence::Bound(_)) {
                    names.remove(&name);
                }
                // The command fails where the name is not set.
                if fact == Existence::Pending {
                    unset.insert(name);
                }
            }
        }
        let config = tcl_lexer::LexerConfig::for_profile(self.registry.profile());
        let words = crate::value_transfer::call_literal_words(
            args,
            tokens.as_ref(),
            &config,
            self.registry.profile(),
        );
        let words: Vec<Option<&str>> = words.iter().flatten().map(Option::as_deref).collect();
        let either = Existence::Bound(BindingKind::Either);
        for (name, step) in self.callees.steps(command, &words) {
            if matches!(step.apply(Existence::Unbound), Existence::Bound(_)) {
                names.insert(name.clone());
            } else {
                names.remove(&name);
            }
            if step.apply(either) != either {
                unset.insert(name);
            }
        }
        Outcome {
            names,
            unset,
            ..Outcome::default()
        }
    }

    fn source_of(&self, statement: &Statement) -> &str {
        let span = statement.span();
        let range = span.start() as usize..span.end() as usize;
        self.source.get(range).unwrap_or_default()
    }

    fn command(self, statement: &Statement) -> Outcome {
        let mut outcome = self.steps(&statement_word_steps(statement, self.registry));
        let stops = outcome.stops;
        outcome.then(self.own_writes(statement));
        outcome.stops |= stops;
        let (Statement::Call { args, tokens, .. } | Statement::Barrier { args, tokens, .. }) =
            statement
        else {
            outcome.stops |= matches!(statement, Statement::Return { .. });
            if outcome.stops {
                outcome.left = Some(outcome.names.clone());
            }
            return outcome;
        };
        let command = statement.canonical_command_or_source();
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let braced = |index: usize| {
            tokens
                .as_ref()
                .is_some_and(|tokens| tokens.arg_is_braced_literal(index))
        };
        let interpreter = self
            .registry
            .body_interpreter(command, &refs)
            .resolve_with(|index| {
                let word = refs.get(index).copied()?;
                (braced(index) || !word.contains(['$', '[', '\\'])).then_some(word)
            });
        let bodies = self.registry.plain_body_arg_indices(command, &refs);
        for index in bodies
            .into_iter()
            .filter(|_| interpreter == InterpreterScope::Current)
        {
            let timing = self
                .registry
                .script_timing_with_reachability(command, &refs, index, None);
            if braced(index) && timing == Some(ScriptTiming::SameInvocation) {
                outcome.names.extend(self.text(refs[index]).anyhow());
            }
        }
        let completion = self.registry.exact_invocation_completion(
            command,
            &refs,
            self.registry.own_surface_query(),
        );
        if completion.is_some_and(|completion| completion != OK) {
            outcome.stops = true;
            outcome.left = Some(outcome.names.clone());
        }
        outcome
    }
}

const OK: tcl_registry::registry::ExactInvocationCompletion =
    tcl_registry::registry::ExactInvocationCompletion::Tcl(tcl_core_types::Code::Ok);

/// What is written whichever of `arms` runs.
fn any_of(arms: Vec<Outcome>) -> Outcome {
    let stops = arms.iter().all(|arm| arm.stops);
    let mut names = None;
    let mut left = None;
    let mut unset = Names::new();
    for arm in arms {
        unset.extend(arm.unset);
        if stops || !arm.stops {
            names = both(names, Some(arm.names));
        }
        left = both(left, arm.left);
    }
    Outcome {
        names: names.unwrap_or_default(),
        unset,
        left,
        stops,
    }
}

/// The body that a literal subject selects by an equal literal pattern.
fn literal_arm<'a>(subject: &str, arms: &'a [SwitchArm], exact: bool) -> Option<&'a Script> {
    let literal = |text: &str| !text.contains(['$', '[', '\\']);
    if !exact || !literal(subject) || !arms.iter().all(|arm| literal(&arm.pattern)) {
        return None;
    }
    let at = arms.iter().position(|arm| arm.pattern == subject)?;
    arms[at..].iter().find_map(|arm| arm.body.as_ref())
}

/// Whether the list is a literal with an element.
fn runs_once(group: &ForeachIterator) -> bool {
    let literal = group.list_braced || !group.list_arg.contains(['$', '[', '\\']);
    literal && !group.list_arg.trim().is_empty()
}

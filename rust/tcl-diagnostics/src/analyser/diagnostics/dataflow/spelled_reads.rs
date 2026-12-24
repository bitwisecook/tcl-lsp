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

use tcl_binding::existence_query::QueryReading;
use tcl_lexer::{LexerConfig, Span, TokenType};
use tcl_registry::clause_grammar::{ClauseTiming, LoopPhase};
use tcl_registry::evaluation_context::ScriptFrame;
use tcl_registry::facts::FactView as Registry;
use tcl_registry::hover::ScriptTiming;
use tcl_registry::{ArgRole, Traits};
use tcl_source::limits::MAX_BRACKET_TEXT_DEPTH;
use tcl_source::segment::{SegmentedCommand, segment_commands_with_offset_and_config};
use tcl_syntax::naming::{is_qualified, key_tail, without_leading_colons};
use tcl_syntax::word_rules::WordValueRules;

use super::super::helpers::bound_atoms;

/// The variable `name` is of, without its element or a leading `::`.
fn variable_base(name: &str) -> &str {
    tcl_syntax::naming::split_array_name_braced(without_leading_colons(name), true).0
}

fn authored_span(base: u32, start: usize, len: usize) -> Span {
    let offset = |at: usize| base.saturating_add(u32::try_from(at).unwrap_or(u32::MAX));
    Span::new(offset(start), offset(start + len))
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
    let mut names = Vec::new();
    collect_unset_names(text, registry, config, 0, &mut names);
    names.sort_unstable();
    names.dedup();
    names
}

fn commands(script: &str, config: LexerConfig) -> Vec<SegmentedCommand> {
    segment_commands_with_offset_and_config(script, 0, config)
}

fn collect_unset_names(
    text: &str,
    registry: Registry<'_>,
    config: LexerConfig,
    depth: u32,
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
                collect_unset_names(body, registry, config, depth + 1, names);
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

/// The variables and elements `text` substitutes, as it spells them.
pub(super) fn spelled_names(text: &str, config: LexerConfig) -> Vec<String> {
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

/// What a call's grammar says of the variable and of the words it runs.
struct CallShape {
    /// The clause timing of each script word.
    timings: Vec<(usize, ClauseTiming)>,
    /// The script a loop runs after its body.
    next: Option<usize>,
    /// Whether a loop variable list may name the variable.
    loops_over: bool,
    /// Whether a handler's names may. One whose script is the next handler's
    /// leaves its own names set.
    handles: bool,
    /// Whether a list looped over is not a literal empty one.
    iterates: bool,
    scripts: Vec<usize>,
    expressions: Vec<usize>,
}

impl CallShape {
    fn timing(&self, index: usize) -> Option<ClauseTiming> {
        let mut timings = self.timings.iter();
        timings
            .find(|(word, _)| *word == index)
            .map(|(_, timing)| *timing)
    }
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
}

/// Whether a call of the head it is given may set the variable, given whether
/// the call names it.
type SetsVariable<'a> = dyn Fn(&str, bool) -> bool + 'a;

/// What one variable's text says of it so far.
pub(super) struct SpelledReads<'a> {
    base: &'a str,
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
    /// Where the walk first came to a read of the variable.
    seen_at: Option<u32>,
    /// Where it was first set, while it stays set.
    bound_at: Option<u32>,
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
            registry,
            config,
            bound,
            exit: Exit::default(),
            sets_by_name: None,
            vouches: false,
            seen_at: None,
            bound_at: None,
        }
    }

    pub(super) const fn with_procedures(mut self, sets: &'a SetsVariable<'a>) -> Self {
        self.sets_by_name = Some(sets);
        self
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
        for command in commands(script, self.config) {
            self.in_command(&command, script, 0, 0);
        }
    }

    pub(super) const fn is_bound(&self) -> bool {
        self.bound
    }

    /// Whether the walk came to nothing about the variable ahead of `read`.
    pub(super) fn knows_nothing_before(&self, read: Span) -> bool {
        let known = [self.seen_at, self.bound_at].into_iter().flatten().min();
        known.is_none_or(|at| read.end() <= at)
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
        for command in commands(script, self.config) {
            self.exit.command = false;
            let read = self.in_command(&command, script, at, depth);
            if self.bound {
                self.bound_at.get_or_insert(at + command.span.start());
            } else if depth == 0 {
                self.bound_at = None;
            }
            self.exit.script = std::mem::take(&mut self.exit.command)
                || command.texts.split_first().is_some_and(|(head, args)| {
                    let words: Vec<&str> = args.iter().map(String::as_str).collect();
                    self.registry
                        .call_traits(head, &words)
                        .intersects(Traits::TERMINATES_BLOCK | Traits::TRANSFERS_CONTROL)
                });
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
        CallShape {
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
            iterates: clauses()
                .filter(|clause| clause.operand(ArgRole::LoopVarList).is_some())
                .filter_map(|clause| words.get(clause.operand(ArgRole::Value)?))
                .any(|list| !rules.split_list_tolerant(list).is_empty()),
            scripts: self.scripts_in_frame(head, words),
            expressions: self
                .registry
                .arg_indices_for_role(head, words, ArgRole::Expr),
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
        let shape = self.shape(head, &words);
        let next = shape.next;
        // A `for` runs its next script after its body.
        let order = (0..command.argv.len())
            .filter(|word| next.is_none_or(|next| next + 1 != *word))
            .chain(next.map(|next| next + 1));
        // Whether the last condition shows the variable set, by its outcome.
        let (mut met, mut refused) = (false, false);
        // Whether every branch so far that goes on sets it, and whether the
        // last one is chosen where no other is.
        let (mut arms, mut conditional) = (None, true);
        let mut passed = false;
        for word in order {
            let token = command.argv.get(word)?;
            let text = command.texts.get(word)?;
            let start = token.span.start() as usize;
            let end = command
                .argv
                .get(word + 1)
                .map_or(command.span.end(), |next| next.span.start());
            let raw = script.get(start..(end as usize).min(script.len()))?;
            let argument = word.checked_sub(1);
            let is = |roles: &[usize]| argument.is_some_and(|index| roles.contains(&index));
            let braced = token.kind == TokenType::Str;
            let content = u32::try_from(start + raw.find(text.as_str()).unwrap_or(0)).ok()?;
            let read = if !braced {
                let read = self.in_word(raw, at + token.span.start(), depth);
                if self.exit.command {
                    return read;
                }
                read
            } else if is(&shape.scripts) {
                let timing = shape.timing(argument?);
                let outside = self.bound;
                self.bound |= if conditional { met } else { refused };
                self.bound |= next == argument && passed;
                self.bound |= match timing {
                    Some(ClauseTiming::PerIteration) => shape.loops_over,
                    Some(ClauseTiming::Selected) => shape.handles,
                    _ => false,
                };
                let read = self.in_script(text, at + content, depth + 1);
                match timing {
                    Some(ClauseTiming::Selected) => {
                        if !self.exit.script {
                            arms = Some(arms.unwrap_or(true) && self.bound);
                        }
                        if !conditional {
                            refused = true;
                        }
                        self.bound = outside;
                    }
                    Some(ClauseTiming::PerIteration) => {
                        passed = self.bound;
                        self.bound &= outside;
                    }
                    _ => self.bound |= outside,
                }
                conditional = false;
                read
            } else if is(&shape.expressions) {
                conditional = true;
                self.bound |= refused;
                let asks;
                (met, refused, asks) = self.conditions(text);
                let outside = self.bound;
                self.bound |= asks;
                let read = self.in_word(text, at + content, depth);
                self.exit.command &= !text.contains(['&', '|', '?']);
                if self.exit.command {
                    return read;
                }
                self.bound = outside || (self.bound && !asks);
                read
            } else if argument.is_some_and(|index| self.is_namespace_script(head, &words, index)) {
                // What leaves the script leaves the one it is written in.
                let mut inner = Self::new(self.base, self.registry, self.config, true);
                inner.in_script(text, at + content, depth + 1);
                if inner.exit.script {
                    self.exit.command = true;
                    return None;
                }
                None
            } else {
                None
            };
            if read.is_some() {
                return read;
            }
        }
        if let Some(arms) = arms {
            self.bound = arms && (self.bound || refused);
        } else {
            self.bound |= refused;
        }
        self.bound |= shape.loops_over && shape.iterates;
        self.names(command, &words, script, at)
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

    /// The script words the call runs where it is, before it returns.
    fn scripts_in_frame(&self, head: &str, words: &[&str]) -> Vec<usize> {
        let mut scripts = self
            .registry
            .arg_indices_for_role(head, words, ArgRole::Body);
        if !scripts.is_empty()
            && let Some(invocation) =
                self.registry
                    .resolve_invocation(head, words, self.registry.own_surface_query())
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
        self.bound |= traits.contains(Traits::CREATES_SCOPE_ALIAS)
            && words
                .iter()
                .any(|word| is_qualified(word.as_bytes()) && key_tail(word) == self.base);
        let named: Vec<usize> = (0..words.len())
            .filter(|index| variable_base(words[*index]) == self.base)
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
            self.bound |= self.registry.get(without_leading_colons(head)).is_none()
                && self.sets_by_name.is_some_and(|sets| sets(head, false));
            return None;
        };
        if traits.contains(Traits::DESTROYS_VARIABLE) {
            self.bound = false;
            return None;
        }
        let read = [ArgRole::VarRead, ArgRole::VarCell]
            .into_iter()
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
        self.bound |= writes
            || traits.contains(Traits::CREATES_SCOPE_ALIAS)
            || !shipped && self.sets_by_name.is_some_and(|sets| sets(head, true));
        let index = read.or_else(|| (self.vouches && shipped && !self.bound).then_some(first))?;
        (!bound && (!writes || read.is_some())).then(|| {
            let token = command.argv[index + 1];
            authored_span(at, token.span.start() as usize, words[index].len())
        })
    }

    /// Whether the variable is known set where `condition` is true, where it
    /// is false, and whether it asks about the variable at all.
    fn conditions(&self, condition: &str) -> (bool, bool, bool) {
        let expr =
            tcl_expr::expr::parser::parse_expr_for_profile(condition, self.registry.profile());
        let queries = QueryReading::for_authored_text(self.registry, self.config);
        let mut asks = false;
        let mut known = |edge: bool| {
            let mut atoms = Vec::new();
            bound_atoms(&expr, edge, &mut atoms, 0);
            atoms.into_iter().any(|(atom, value)| {
                queries.in_expr(atom).is_some_and(|query| {
                    let ours = variable_base(&query.var) == self.base;
                    asks |= ours;
                    ours && value != query.negated
                })
            })
        };
        let met = known(true);
        let unmet = known(false);
        (met, unmet, asks)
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
                    let reads =
                        variable_base(std::str::from_utf8(reference.name).ok()?) == self.base;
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

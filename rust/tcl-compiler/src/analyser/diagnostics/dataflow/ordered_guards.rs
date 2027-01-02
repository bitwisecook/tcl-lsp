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

//! Whether the guard of a conditionally run script rests on a variable the
//! script reads.
//!
//! `test t1 {} -constraints hasx -body {puts $x}` skips its body unless
//! `testConstraint hasx [info exists x]` found `x`, so a read of `x` there is
//! not proven unset however absent `x` is (#3144). The registrations are read
//! from the document, through the variables and procedures their values use.
//! A guard that says nothing about the variable leaves the read alone.

use std::borrow::Cow;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};
use tcl_lexer::{Span, Token, TokenType};
use tcl_registry::clause_grammar::{ClauseTiming, LoopPhase};
use tcl_registry::completion::CompletionCode;
use tcl_registry::hooks::LoweringHookId;
use tcl_registry::invocation_words::InvocationArguments;
use tcl_registry::registry::ExactInvocationCompletion;
use tcl_registry::spec::{CaseListSpec, CommandSpec};
use tcl_registry::substitution::SubstitutionKinds;
use tcl_registry::symbol_def::DefinedSymbolKind;
use tcl_registry::value_transfer::{DomainFact, Existence, FactView};
use tcl_registry::{ArgRole, CommandRegistry, Traits};
use tcl_syntax::naming::{
    bareword_resolution_candidates, element_var_name_braced, is_dynamic_word, is_qualified,
    key_holder_and_tail, qualify,
};
use tcl_syntax::word_rules::WordValueRules;

use self::root_script::Unindexed;
use super::read_verdict::ReadFrame;
use crate::analyser::Analyser;
use crate::cfg::{BlockId, Terminator};
use crate::compilation_unit::FunctionUnit;
use crate::depth_guard::{MAX_BRACKET_TEXT_DEPTH, MAX_EXPR_NODE_DEPTH};
use crate::expr_ast::{BinOp, ExprNode, UnaryOp, expr_text, quoted_string_body};
use crate::ir::Statement;
use crate::loops::dominates;
use crate::realm::HeadVerdict;
use crate::registry_invocation::segmented_command_arguments;
use crate::segmenter::{
    SegmentedCommand, flatten_case_list_clauses, segment_commands_with_offset_and_config,
};
use crate::tcl_expr_eval::{
    ConditionReading, Env, EnvValue, FoldPolicy, PlaceFact, TclValue, condition_edge_facts,
    constant_condition, eval_tcl_expr_with_policy,
};
use crate::unseen_effects::site_precedes;
use crate::var_refs::{command_subst_texts_with_config, scan_var_ref_forms_braced_with_config};
use crate::var_scoping::{
    global_scope_alias_local_indices, is_scope_alias_call, scope_alias_local_indices,
};

mod caught_errors;
mod caught_hosts;
mod caught_success;
pub(super) mod plain_form;
mod root_script;

/// A command that gives a word a meaning: `set n …`, `proc p …`,
/// `testConstraint c …`, `unset n`.
#[derive(Clone)]
struct Definer {
    command: Span,
    /// The [`Index::scopes`] entry of the script it is in, if not the
    /// document's own.
    scope: Option<usize>,
    role: Role,
    /// The namespace it runs in: for a procedure, the one its body does.
    namespace: Rc<str>,
    /// Where the command that decides whether it runs starts: its own, if it
    /// is certain to.
    outer: u32,
    sure: Sure,
    /// Whether it leaves nothing of the value.
    overwrites: bool,
    /// Whether it is a loop that gives the value to each pass.
    loops: bool,
    /// Whether it only links the variable to another, which may have no value.
    links: bool,
    /// The command of the document's own that may write what it is given.
    caller: Option<Call>,
    /// Its place among the definers in the order they run: after those in its
    /// unbraced words, before those in its braced ones.
    order: usize,
}

/// A command word and the namespace it is resolved in.
type Call = (Rc<str>, String);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Procedure,
    /// Registers a constraint, whose value is this word.
    Constraint(Option<Span>),
    Destroyer,
    /// Removes an array's elements, and leaves any other variable.
    Reducer,
    Other,
}

/// Whether a command is certain to run.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sure {
    Always,
    /// When the procedure it is in does.
    There,
    No,
}

/// How much of a script is certain to run.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Certain {
    /// All of it: a namespace's.
    All,
    /// Its first command: a `catch` script's.
    First,
    /// All of it, before the command it is a word of: a bracketed script's.
    Eager,
    /// None of it: the rest of the expression it is in decides.
    Chosen,
    Nothing,
}

impl Certain {
    /// This, of a script whose command is `certain` to run or not.
    fn given(self, certain: bool) -> Self {
        if certain || self == Self::Chosen {
            self
        } else {
            Self::Nothing
        }
    }
}

/// A script that is word `word` of `command`, or part of one it evaluates.
struct Scope {
    command: Span,
    word: Option<usize>,
    parent: Option<usize>,
    /// The definer of the procedure it is in.
    procedure: Option<usize>,
    /// In the frame of a procedure's body.
    local: bool,
    /// In a procedure's body, in whatever frame.
    deferred: bool,
    /// Whether it runs in a frame another command around it selects, and in
    /// no namespace entered since.
    shifted: bool,
    certain: Certain,
    /// The same, when the procedure it is in runs.
    certain_there: Certain,
    /// The outermost script of a `catch` or `try` of the document's own code
    /// that it is in, which stops its errors.
    catcher: Option<usize>,
    /// The namespace its command runs in.
    namespace: Rc<str>,
    outer: u32,
}

#[derive(Default)]
struct Index {
    /// How many commands have been given their order.
    ran: usize,
    scopes: Vec<Scope>,
    definers: Vec<Definer>,
    constraints: FxHashMap<String, Vec<usize>>,
    /// The procedures by qualified name, and by its tail.
    procedures: FxHashMap<String, Vec<usize>>,
    procedure_tails: FxHashMap<String, Vec<usize>>,
    /// The writers and destroyers of each variable: an array element under a
    /// literal key, or a whole name.
    by_variable: FxHashMap<String, Vec<usize>>,
    /// Those of an array's elements, by the array.
    by_element: FxHashMap<String, Vec<usize>>,
    /// The commands outside any procedure that run a script in another frame.
    elsewhere: Vec<Span>,
    /// Those of them whose errors a `catch` or `try` stops, with
    /// [`Scope::catcher`].
    caught: Vec<(Span, usize)>,
    /// The commands that link variables, each with the tails of their names.
    links: Vec<(Span, Vec<String>)>,
    /// The writers of a qualified name.
    qualified: FxHashSet<usize>,
    /// The variables a namespace has as its own, and from where.
    declared: FxHashMap<String, u32>,
    /// The document's own calls of its procedures without arguments that are
    /// certain to be made, each with where it ends.
    calls: Vec<(Call, u32)>,
    /// The registrations of a computed name, with its spelling.
    dynamic: Vec<(String, usize)>,
}

/// The words of a command that are not evidence of what it uses.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Skip {
    /// The word it defines.
    Defined,
    /// The script the definer is in, if that is all of a word: the rest of an
    /// expression may decide whether a script in it runs.
    Body(Option<usize>),
}

/// Whether some text may write a variable it does not spell.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Unspelled {
    #[default]
    No,
    /// Through links to names it computes.
    Linked,
    Written,
}

/// The variables and commands some text uses.
#[derive(Default)]
struct Uses {
    /// Qualified variable names.
    names: FxHashSet<String>,
    /// Those of `names` that a procedure's body can only mean globally.
    global: FxHashSet<String>,
    commands: FxHashSet<Call>,
    /// Constraints whose value it reads.
    constraints: FxHashSet<String>,
    /// Variables that hold the name of a variable it uses.
    named_by: FxHashSet<String>,
    /// What a command of the document's own is given, which it uses if it
    /// reaches its caller's frame.
    passed: Vec<Passed>,
    shifts_frame: bool,
    /// Whether it reaches variables it does not spell.
    reaches_frame: bool,
    /// Whether it may write a variable it does not spell: it reaches one in
    /// another way than by a script it spells for another frame.
    unspelled: Unspelled,
    /// The variables of another frame it writes by a qualified name.
    written: FxHashSet<String>,
    /// Those it writes in the frame it runs in, if that is the global one.
    unqualified: FxHashSet<String>,
    /// Those it links, which a write through the link may set.
    linked: FxHashSet<String>,
    /// The scripts it runs whose writers the index does not hold: one its
    /// words spell between them, or a lambda's that reaches another frame.
    unindexed: Vec<Unindexed>,
}

/// What a call of a command of the document's own is given.
struct Passed {
    call: Call,
    given: Rc<Uses>,
    /// Whether every word says what it is.
    literal: bool,
}

impl Uses {
    fn add(&mut self, name: String, global: bool) {
        if global {
            self.global.insert(name.clone());
        }
        self.names.insert(name);
    }

    /// Record what `call` is given.
    fn pass(&mut self, call: Call, given: Self, literal: bool) {
        self.shifts_frame |= given.shifts_frame;
        self.reaches_frame |= given.reaches_frame;
        self.unspelled = self.unspelled.max(given.unspelled);
        self.written.extend(given.written.iter().cloned());
        self.linked.extend(given.linked.iter().cloned());
        self.unindexed.extend(given.unindexed.iter().cloned());
        let given = Rc::new(given);
        self.passed.push(Passed {
            call,
            given,
            literal,
        });
    }

    /// Record that it may use variables it does not spell.
    fn reach_unspelled(&mut self, reaches: bool) {
        self.reaches_frame |= reaches;
        if reaches {
            self.unspelled = Unspelled::Written;
        }
    }

    /// Record whether it links a variable whose name it computes.
    fn link_computed(&mut self, links: bool) {
        if links {
            self.unspelled = self.unspelled.max(Unspelled::Linked);
        }
    }

    /// Drop what a procedure's body means locally.
    fn keep_global(&mut self) {
        self.names = std::mem::take(&mut self.global);
        self.named_by.clear();
        for passed in &mut self.passed {
            if let Some(given) = Rc::get_mut(&mut passed.given) {
                given.keep_global();
            }
        }
    }
}

/// The variable `name` spells in `namespace`, and the global one a read of it
/// falls back to where the namespace has none. An element under a computed key
/// may be any, so it is the array; a `literal` name has none.
fn identities(name: &str, literal: bool, namespace: &str) -> (String, Option<String>) {
    let name = element_var_name_braced(name, literal);
    let array = base(name);
    let own = qualify(namespace, array) + &name[array.len()..];
    let global = qualify("::", array) + &name[array.len()..];
    let fallback = (global != own).then_some(global);
    (own, fallback)
}

/// The variables a definition of which defines `name` or part of it.
fn containers(name: &str) -> impl Iterator<Item = &str> {
    let array = base(name);
    std::iter::once(name).chain((array != name).then_some(array))
}

/// Whether `expr`, whose variables hold what `env` says, is certain to divide
/// by zero.
pub(super) fn divides_by_zero(expr: &ExprNode, env: &Env, policy: FoldPolicy) -> bool {
    let value = |expr: &ExprNode| eval_tcl_expr_with_policy(expr, env, policy);
    match expr {
        ExprNode::Binary {
            op: BinOp::Div | BinOp::Mod,
            left,
            right,
        } => {
            matches!(value(left), Some(TclValue::Int(_)))
                && matches!(value(right), Some(TclValue::Int(0)))
        }
        ExprNode::Unary { operand, .. } => divides_by_zero(operand, env, policy),
        _ => false,
    }
}

/// Whether `script` spells the variable `name`, in whatever namespace.
fn mentions(script: &str, name: &str) -> bool {
    let variable = key_holder_and_tail(base(name)).1;
    script
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .any(|word| word == variable)
}

fn command_args(command: &SegmentedCommand) -> Vec<&str> {
    command.args().iter().map(String::as_str).collect()
}

/// Where statement `index` of `block`, or its terminator (-1), ends.
fn read_end(fu: &FunctionUnit, (block, index): (BlockId, i32)) -> u32 {
    let body = fu.cfg.blocks.get(&block);
    let span = body.and_then(|body| match usize::try_from(index) {
        Ok(index) => body.statements.get(index).map(Statement::span),
        Err(_) => body.terminator.as_ref().and_then(Terminator::span),
    });
    span.map_or(u32::MAX, |span| fu.abs_span(span).end())
}

/// Where `text` has the word `name`, other than as what a `$` reads.
pub(super) fn spellings_in<'t>(text: &'t str, name: &'t str) -> impl Iterator<Item = usize> + 't {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(name)
        .map(|(at, _)| at)
        .filter(move |&at| {
            let before = text[..at].trim_end_matches(|c| part(c) || c == ':');
            let read = before.ends_with('$') || before.ends_with("${");
            !read && !text[..at].ends_with(part) && !text[at + name.len()..].starts_with(part)
        })
}

/// The variables some text rests on.
#[derive(Default)]
struct Names {
    exact: FxHashSet<String>,
    /// The arrays an element of which is in `exact`.
    arrays: FxHashSet<String>,
}

impl Names {
    /// Whether they say anything of a read that may reach one of `read`.
    fn concern(&self, read: &[String]) -> bool {
        read.iter().any(|name| {
            containers(name).any(|name| self.exact.contains(name)) || self.arrays.contains(name)
        })
    }
}

/// A read a guard is asked about.
struct Read {
    /// The variables it may reach, nearest first.
    names: Vec<String>,
    /// Whether it reads a procedure's own variable.
    local: bool,
    /// Whether the guard is substituted in the frame of the read: tcltest
    /// evaluates one in braces globally.
    substituted: bool,
}

/// What a satisfied constraint says of a variable.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Says {
    Nothing,
    MayBeSet,
    Unset,
}

impl Says {
    /// Of constraints that all hold.
    fn all(says: &[Self]) -> Self {
        [Self::Unset, Self::MayBeSet]
            .into_iter()
            .find(|fact| says.contains(fact))
            .unwrap_or(Self::Nothing)
    }

    /// Of constraints one of which holds.
    fn any(says: &[Self]) -> Self {
        match says {
            [first, rest @ ..] if rest.iter().all(|says| says == first) => *first,
            _ => Self::Nothing,
        }
    }
}

/// How a script completes if that is certain not to be normally.
type Leaves = Option<ExactInvocationCompletion>;

/// Scripts by their depth, and by the offset where that decides what a command
/// of them is.
type ScriptsAt<T> = FxHashMap<(u32, Option<u32>), FxHashMap<Box<str>, T>>;

/// The variables that commands defined in the scripts of tests may write, or
/// `None` for any: many names at each of many calls take too long to follow.
#[derive(Clone)]
pub(super) struct ScriptWrites(pub(super) Option<FxHashSet<String>>);

impl Default for ScriptWrites {
    fn default() -> Self {
        Self(Some(FxHashSet::default()))
    }
}

impl ScriptWrites {
    /// The most names, and the most commands that run each other.
    const MOST: usize = 64;

    pub(super) fn add(&mut self, names: &FxHashSet<String>) {
        if let Some(written) = &mut self.0 {
            written.extend(names.iter().cloned());
            if written.len() > Self::MOST {
                self.0 = None;
            }
        }
    }
}

/// A command that the script of a test defines.
#[derive(Default)]
struct ScriptDefinition {
    written: FxHashSet<String>,
    /// The commands it runs, by the tail of the name.
    calls: FxHashSet<String>,
}

/// What is known of one document's guards, whichever of its functions asks.
#[derive(Default)]
pub(in crate::analyser::diagnostics) struct GuardCache {
    index: OnceCell<Index>,
    /// The variables each definer rests on, by its place in the index.
    rests_on: RefCell<FxHashMap<usize, Rc<Names>>>,
    /// Whether the values of variables keep each of the scopes from running.
    ruled_out: RefCell<FxHashMap<usize, bool>>,
    /// What each command uses, by its start, the word left out and whether
    /// that is less a procedure's own variables.
    uses: RefCell<FxHashMap<(u32, Skip, bool), Rc<Uses>>>,
    /// Whether each command reaches its caller's frame.
    reaching: RefCell<FxHashMap<Call, bool>>,
    /// The namespace at each offset asked about.
    namespaces: RefCell<FxHashMap<u32, Rc<str>>>,
    /// Whether each offset asked about is in a procedure.
    deferred: RefCell<FxHashMap<u32, bool>>,
    /// Where the document may run what the command at each offset defines.
    called: RefCell<FxHashMap<u32, Rc<Option<Vec<u32>>>>>,
    /// How each script completes that is asked about. Each level of nested
    /// scripts asks about all those within it.
    leaves: RefCell<ScriptsAt<Leaves>>,
    /// Whether the offset may decide what a command is that was asked about
    /// since this was cleared.
    placed: Cell<bool>,
    /// Where the document may have caught an error, and which procedures do.
    caught: OnceCell<caught_errors::CaughtErrors>,
    /// The commands that the scripts of tests define, by the tail of the name.
    defined_in_scripts: RefCell<FxHashMap<String, ScriptDefinition>>,
    catching: RefCell<caught_errors::Catching>,
}

#[cfg(test)]
impl GuardCache {
    /// How many scripts it has read to learn how they complete.
    pub(super) fn scripts_read(&self) -> usize {
        self.leaves.borrow().values().map(FxHashMap::len).sum()
    }
}

/// The guards of one document's scripts, indexed on first use.
pub(super) struct Guards<'a> {
    analyser: &'a Analyser,
    registry: &'a CommandRegistry,
    cache: &'a GuardCache,
    /// The function whose reads are asked about.
    frame: &'a ReadFrame<'a>,
}

/// A registration that may be in force, and the word that is its value where
/// it spells one.
type Registration<'a> = (usize, Option<&'a str>);

impl<'a> Guards<'a> {
    pub(super) fn new(
        analyser: &'a Analyser,
        registry: &'a CommandRegistry,
        frame: &'a ReadFrame<'a>,
    ) -> Self {
        Self {
            analyser,
            registry,
            cache: frame.guards,
            frame,
        }
    }

    /// Whether the script `guard` admits may find `name` set because of what
    /// the guard tests, though nothing shows `name` set before it.
    pub(super) fn may_rest_on(&self, guard: Span, name: &str) -> bool {
        let spelled = self.slice(guard);
        let text = unbraced(spelled);
        let constant = self.constant(text).filter(|_| !spelled.starts_with('{'));
        let text = constant.unwrap_or(Cow::Borrowed(text));
        let read = Read {
            names: self.read_at(name, guard.start()),
            local: self.is_own_local(name),
            substituted: !spelled.starts_with('{'),
        };
        self.admits(&text, true, &read, guard.start(), 0) == Says::MayBeSet
    }

    /// Whether a script that runs before statement `index` of `block` in a
    /// frame other than the global one it stands in, such as a namespace's,
    /// may set the global `name`.
    pub(super) fn script_elsewhere_may_set(
        &self,
        fu: &FunctionUnit,
        (block, index): (BlockId, i32),
        name: &str,
    ) -> bool {
        let elsewhere = &self.index().elsewhere;
        let read = read_end(fu, (block, index));
        let sets = |site: Span, precedes: &dyn Fn() -> bool| {
            let site = site.as_range();
            let mut inside = elsewhere
                .iter()
                .filter(|command| {
                    // One that a loop runs after the read is too late for the first pass.
                    site.contains(&(command.start() as usize)) && command.start() < read
                })
                .peekable();
            inside.peek().is_some()
                && precedes()
                && inside.any(|command| {
                    self.sets_from_elsewhere(fu, *command, name, read)
                        && !self.unset_elsewhere(name, (command.end(), read))
                })
        };
        self.frame.initial_global
            && !elsewhere.is_empty()
            && (self.surely_set_elsewhere(name, read)
                || fu.ssa.blocks.iter().any(|(&from, body)| {
                    let condition = fu.cfg.blocks.get(&from).and_then(|from| {
                        let end = from.terminator.as_ref();
                        end.filter(|end| matches!(end, Terminator::Branch { .. }))?
                            .span()
                    });
                    body.statements.iter().enumerate().any(|(at, entry)| {
                        sets(entry.statement.span(), &|| {
                            site_precedes(&fu.ssa, (from, at), (block, index))
                        })
                    }) || condition.is_some_and(|condition| {
                        sets(condition, &|| {
                            from != block && dominates(&fu.ssa, from, block)
                        })
                    })
                }))
    }

    /// Whether a command that is certain to run before `read`, in a frame
    /// another one selects, sets the global `name`, which none unsets since.
    fn surely_set_elsewhere(&self, name: &str, read: u32) -> bool {
        let index = self.index();
        index.writers(&identities(name, true, "::").0).any(|id| {
            let writer = &index.definers[id];
            writer.role == Role::Other
                && writer.overwrites
                && !writer.links
                && index.may_create(id)
                && self.surely_runs_elsewhere(id, (0, read))
                && !self.unset_elsewhere(name, (writer.command.end(), read))
        })
    }

    /// Whether a command that is certain to run between the two places, in a
    /// frame another one selects, unsets the global `name`.
    fn unset_elsewhere(&self, name: &str, between: (u32, u32)) -> bool {
        let index = self.index();
        index
            .by_variable
            .get(&identities(name, true, "::").0)
            .into_iter()
            .flatten()
            .any(|&id| {
                index.definers[id].role == Role::Destroyer
                    && self.surely_runs_elsewhere(id, between)
            })
    }

    fn surely_runs_elsewhere(&self, id: usize, (from, to): (u32, u32)) -> bool {
        let index = self.index();
        let definer = &index.definers[id];
        let inside = |command: &Span| command.as_range().contains(&(definer.start() as usize));
        definer.is_sure()
            && from <= definer.start()
            && definer.command.end() <= to
            && index.elsewhere.iter().any(inside)
    }

    /// Whether a link to the global `name` that a script of an opaque
    /// statement makes may give it a value for the read in the statement at
    /// `read`.
    pub(super) fn caught_link_may_set(
        &self,
        fu: &FunctionUnit,
        read: (BlockId, i32),
        name: &str,
    ) -> bool {
        self.frame.initial_global
            && (fu.cfg.blocks.values())
                .flat_map(|block| &block.statements)
                .flat_map(crate::var_observability::script_links)
                .any(|(linked, _)| linked == base(name))
            && self.link_may_set(fu, read, name)
    }

    /// Whether something may write the global `name` through a link before the
    /// statement at `read` ends.
    pub(super) fn link_may_set(&self, fu: &FunctionUnit, read: (BlockId, i32), name: &str) -> bool {
        self.sets_through_links(&identities(name, true, "::").0, read_end(fu, read))
    }

    /// Whether `head args` runs a script in a frame of its own choosing.
    fn runs_elsewhere(&self, head: &str, args: &[&str]) -> bool {
        let has = |role| {
            !self
                .registry
                .arg_indices_for_role(head, args, role)
                .is_empty()
        };
        has(ArgRole::LambdaLiteral)
            || (has(ArgRole::NamespaceName) && has(ArgRole::Body))
            || self
                .registry
                .call_traits(head, args)
                .contains(Traits::EVALUATES_IN_SHIFTED_FRAME)
    }

    /// Whether the script `command` runs in another frame may give the global
    /// `name` a value for a read that ends at `read`.
    fn sets_from_elsewhere(&self, fu: &FunctionUnit, command: Span, name: &str, read: u32) -> bool {
        let namespace = self.namespace_at(command.start());
        let uses = self.span_uses(command, Skip::Defined, false, &namespace);
        let (global, _) = identities(name, true, "::");
        let index = self.index();
        let writes = index.writers(&global).any(|id| {
            let writer = &index.definers[id];
            command.as_range().contains(&(writer.start() as usize))
                && !index.is_deferred(writer.scope)
                && index.may_create(id)
                && !writer.links
        });
        let writes = writes || containers(&global).any(|name| uses.written.contains(name));
        // The other effects of a script that `list` builds are known where the
        // statement stands ([`crate::cfg::Function::opaque_scripts`]).
        let mut built = fu.cfg.built_elsewhere.iter();
        if !writes && built.any(|statement| statement.start() == command.start()) {
            return false;
        }
        (writes && !self.command_may_leave(fu, command, &global))
            || uses.unspelled != Unspelled::No
            || (containers(&global).any(|name| uses.linked.contains(name))
                && self.sets_through_links(&global, read))
            || uses.unindexed.iter().any(|script| {
                mentions(&script.text, &global)
                    && !self.unindexed_may_leave(fu, script, (command, &global))
            })
            || uses.commands.iter().any(|call| {
                self.reaches_caller(call)
                    && (!self.only_links_when_called(call)
                        || self.sets_through_links(&global, read))
                    && !self.is_given_others(call, &uses, &global)
            })
            || self.calls_a_writer(&uses, &global)
    }

    /// Whether something ahead of `read` may give a value to a variable that
    /// the document's links tie to `name`: a command that writes `name`, or any
    /// text but a `$` read that has the name of another.
    fn sets_through_links(&self, name: &str, read: u32) -> bool {
        let index = self.index();
        let writes = |id: usize| {
            let definer = &index.definers[id];
            definer.role == Role::Other && !definer.links && definer.outer < read
        };
        let is_global =
            |id: usize| !index.is_local(index.definers[id].scope) || self.is_shared(id, name);
        if index.writers(name).any(|id| writes(id) && is_global(id)) {
            return true;
        }
        let mut tied = vec![key_holder_and_tail(base(name)).1];
        let mut next = 0;
        while let Some(&name) = tied.get(next) {
            next += 1;
            // A computed name may be any.
            if !is_constraint_name(name) {
                return true;
            }
            for (_, names) in &index.links {
                if names.iter().any(|linked| linked == name) {
                    for linked in names {
                        if !tied.contains(&linked.as_str()) {
                            tied.push(linked);
                        }
                    }
                }
            }
        }
        let source: &str = &self.analyser.source;
        let end = source.len().min(read as usize);
        let tail = |name| key_holder_and_tail(base(name)).1;
        let mut written = index.by_variable.iter();
        written
            .any(|(name, ids)| tied[1..].contains(&tail(name)) && ids.iter().copied().any(writes))
            || tied[1..].iter().any(|name| {
                spellings_in(source.get(..end).unwrap_or(source), name)
                    .any(|at| !(index.links.iter()).any(|(link, _)| link.as_range().contains(&at)))
            })
    }

    /// Whether all the document's procedures `call` may name do is link
    /// variables.
    fn only_links_when_called(&self, call: &Call) -> bool {
        let called = self.index().called(call);
        let known = !called.is_empty();
        let mut called = called.into_iter();
        known
            && called.all(|id| {
                let definer = self.slice(self.index().definers[id].command);
                self.commands(definer, 0).iter().all(|command| {
                    self.bodies(command)
                        .is_some_and(|bodies| bodies.iter().all(|body| self.links_alone(body, 0)))
                })
            })
    }

    /// Whether all `script` does, in whatever frame, is link variables by
    /// names it spells.
    fn links_alone(&self, script: &str, depth: u32) -> bool {
        !MAX_BRACKET_TEXT_DEPTH.exceeded(depth)
            && !script.contains(['[', '$'])
            && self.commands(script, 0).iter().all(|command| {
                self.only_links(command)
                    || (!command.texts.is_empty()
                        && self.runs_elsewhere(&command.texts[0], &command_args(command))
                        && self.bodies(command).is_some_and(|bodies| {
                            bodies.iter().all(|body| self.links_alone(body, depth + 1))
                        }))
            })
    }

    /// The braced scripts of `command`, or `None` if it has none or another
    /// one.
    fn bodies<'t>(&self, command: &'t SegmentedCommand) -> Option<Vec<&'t str>> {
        let head = command.texts.first()?;
        let bodies =
            self.registry
                .arg_indices_for_role(head, &command_args(command), ArgRole::Body);
        let last = *bodies.last()? + 1;
        (last + 1 == command.texts.len())
            .then_some(bodies)?
            .into_iter()
            .map(|index| is_braced(command, index + 1).then(|| command.texts[index + 1].as_str()))
            .collect()
    }

    /// The tails of the names `script` links, if all it does is link variables.
    fn linked_tails(&self, script: &str) -> Vec<String> {
        let mut tails = Vec::new();
        for command in self.commands(script, 0) {
            let linked = self.names_linked(&command);
            if linked.is_empty() {
                return Vec::new();
            }
            tails.extend(linked);
        }
        tails
    }

    /// The tails of the names `command` links, if it links any.
    fn names_linked(&self, command: &SegmentedCommand) -> Vec<String> {
        if command.texts.is_empty() || self.links(command) != (true, false) {
            return Vec::new();
        }
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let mut words = self.written(&command.texts[0], &args);
        words.extend(self.registry.arg_indices_for_role(
            &command.texts[0],
            &args,
            ArgRole::VarCell,
        ));
        words
            .into_iter()
            .map(|index| self.name_word(command, index + 1).0)
            .map(|name| key_holder_and_tail(base(&name)).1.to_owned())
            .collect()
    }

    /// Whether a procedure `uses` calls, at any depth, has a command that
    /// writes the global `name`.
    fn calls_a_writer(&self, uses: &Uses, name: &str) -> bool {
        let index = self.index();
        let writers: Vec<u32> = index
            .writers(name)
            .filter(|&id| {
                let definer = &index.definers[id];
                !definer.links && (!index.is_local(definer.scope) || self.is_shared(id, name))
            })
            .map(|id| index.definers[id].start())
            .collect();
        let mut seen = uses.commands.clone();
        let mut calls: Vec<Call> = seen.iter().cloned().collect();
        while let Some(call) = calls.pop() {
            for id in index.called(&call) {
                let definer = &index.definers[id];
                let body = definer.command.as_range();
                if writers.iter().any(|&at| body.contains(&(at as usize))) {
                    return true;
                }
                let uses = self.span_uses(definer.command, Skip::Defined, true, &definer.namespace);
                let new = uses.commands.iter().filter(|call| !seen.contains(*call));
                let new: Vec<Call> = new.cloned().collect();
                seen.extend(new.iter().cloned());
                calls.extend(new);
            }
        }
        false
    }

    /// Whether `name` is the procedure's own, which no guard registered
    /// outside it can be about.
    fn is_own_local(&self, name: &str) -> bool {
        let variable = base(name);
        !self.frame.initial_global
            && !is_qualified(variable.as_bytes())
            && !self.frame.scope_aliases.contains(variable)
    }

    /// The variables a read of `name` at `at` may reach, nearest first.
    fn read_at(&self, name: &str, at: u32) -> Vec<String> {
        let namespace = self.namespace_at(at);
        let (own, fallback) = identities(name, true, &namespace);
        let fallback = fallback.filter(|_| !self.index().declares(base(&own), at));
        std::iter::once(own).chain(fallback).collect()
    }

    fn namespace_at(&self, at: u32) -> Rc<str> {
        let mut namespaces = self.cache.namespaces.borrow_mut();
        Rc::clone(namespaces.entry(at).or_insert_with(|| {
            let root = &self.analyser.result.global_scope;
            crate::analyser::scope::command_resolution_namespace_at(root, at).into()
        }))
    }

    /// Record a use of the variable `spelled` in `namespace`.
    fn use_name(&self, spelled: &str, namespace: &str, at: u32, uses: &mut Uses) {
        self.use_variable((spelled, false), namespace, at, uses);
    }

    /// [`Self::use_name`], of a name that may be `literal`.
    fn use_variable(
        &self,
        (spelled, literal): (&str, bool),
        namespace: &str,
        at: u32,
        uses: &mut Uses,
    ) {
        let (own, fallback) = identities(spelled, literal, namespace);
        if base(spelled).is_empty() {
            return;
        }
        if !literal && is_dynamic_word(base(spelled)) {
            uses.reaches_frame = true;
            self.named_by(spelled, namespace, uses);
            return;
        }
        let global = is_qualified(base(spelled).as_bytes());
        if let Some(fallback) = fallback.filter(|_| !self.index().declares(base(&own), at)) {
            uses.add(fallback, global);
        }
        uses.add(own, global);
    }

    /// Record that the variables `text` substitutes hold a variable's name.
    fn named_by(&self, text: &str, namespace: &str, uses: &mut Uses) {
        for (form, literal) in self.references(text) {
            let (own, fallback) = identities(&form, literal, namespace);
            uses.named_by.extend(std::iter::once(own).chain(fallback));
        }
    }

    fn slice(&self, span: Span) -> &'a str {
        self.analyser
            .source
            .get(span.as_range())
            .unwrap_or_default()
            .trim_end_matches(|c: char| c.is_whitespace() || c == '\\')
    }

    /// The commands of the script `text`, which starts at `start`, each under
    /// the name Tcl reads its first word as.
    fn commands(&self, text: &str, start: u32) -> Vec<SegmentedCommand> {
        let config = self.analyser.lexer_config();
        let mut commands = segment_commands_with_offset_and_config(text, start, config);
        for command in &mut commands {
            if !command.texts.is_empty()
                && let (Cow::Owned(name), true) = self.name_word(command, 0)
            {
                command.texts[0] = name;
            }
        }
        commands
    }

    /// The name word `index` of `command` spells, and whether it is literal:
    /// one that nothing is substituted in.
    fn name_word<'t>(&self, command: &'t SegmentedCommand, index: usize) -> (Cow<'t, str>, bool) {
        let text = &command.texts[index];
        if is_braced(command, index) {
            return (Cow::Borrowed(text), true);
        }
        self.constant(text)
            .map_or((Cow::Borrowed(text), false), |name| (name, true))
    }

    /// Whether word `index` of `command` is what is written, in braces or not.
    fn is_verbatim(&self, command: &SegmentedCommand, index: usize) -> bool {
        is_braced(command, index)
            || (self.name_word(command, index).1 && !command.texts[index].contains('\\'))
    }

    /// The variables `text` refers to, each with whether its name is literal.
    fn references(&self, text: &str) -> Vec<(String, bool)> {
        let config = self.analyser.lexer_config();
        scan_var_ref_forms_braced_with_config(text, config)
            .into_iter()
            .map(|(name, braced)| match self.constant(&name) {
                Some(constant) if !braced => (constant.into_owned(), true),
                _ => (name, braced),
            })
            .collect()
    }

    /// What the unbraced `text` is, if it substitutes nothing.
    fn constant<'t>(&self, text: &'t str) -> Option<Cow<'t, str>> {
        let config = self.analyser.lexer_config();
        if text.contains(['$', '['])
            && !(scan_var_ref_forms_braced_with_config(text, config).is_empty()
                && command_subst_texts_with_config(text, config).is_empty())
        {
            return None;
        }
        config.read_escapes(text)
    }

    /// What the constraint expression `text` being `holds` says of `read`.
    fn admits(&self, text: &str, holds: bool, read: &Read, at: u32, depth: u32) -> Says {
        let text = text.trim();
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) || text.is_empty() {
            return Says::Nothing;
        }
        if text.split_whitespace().all(is_constraint_name) {
            let says: Vec<_> = text
                .split_whitespace()
                .map(|name| self.constraint(name, holds, read, at))
                .collect();
            return if holds {
                Says::all(&says)
            } else {
                Says::any(&says)
            };
        }
        let named = !text.contains(['$', '[']);
        let source = if named {
            Cow::Owned(constraint_values(text))
        } else {
            Cow::Borrowed(text)
        };
        let expr = crate::parse_expr_for_profile(&source, self.registry.profile());
        let says = if named {
            // One tcltest cannot evaluate skips the test.
            (!matches!(expr, ExprNode::Raw { .. }))
                .then(|| {
                    self.condition(&expr, holds, 0, &|expr, holds| {
                        self.compares(expr, holds, read, at)
                    })
                })
                .flatten()
        } else {
            self.condition(&expr, holds, 0, &|expr, holds| {
                self.evaluates(&expr_text(expr), holds, read, at, depth)
            })
        };
        // What never admits a script says nothing against it.
        says.unwrap_or(Says::MayBeSet)
    }

    /// What `expr` being `holds` says, from what `operand` says of each part
    /// that is not a boolean operation. `None` where it is never so.
    fn condition(
        &self,
        expr: &ExprNode,
        holds: bool,
        depth: u32,
        operand: &dyn Fn(&ExprNode, bool) -> Says,
    ) -> Option<Says> {
        if MAX_EXPR_NODE_DEPTH.exceeded(depth) {
            return Some(Says::MayBeSet);
        }
        let policy = FoldPolicy::from_registry(self.registry);
        let part = |expr: &ExprNode, holds| self.condition(expr, holds, depth + 1, operand);
        match expr {
            ExprNode::Unary {
                op: UnaryOp::Not | UnaryOp::WordNot,
                operand: inner,
            } => return part(inner, !holds),
            ExprNode::Binary {
                op: op @ (BinOp::And | BinOp::WordAnd | BinOp::Or | BinOp::WordOr),
                left,
                right,
            } => {
                let sides = [part(left, holds), part(right, holds)];
                return if matches!(op, BinOp::Or | BinOp::WordOr) == holds {
                    let says: Vec<_> = sides.into_iter().flatten().collect();
                    (!says.is_empty()).then(|| Says::any(&says))
                } else {
                    let says: Option<Vec<_>> = sides.into_iter().collect();
                    says.map(|says| Says::all(&says))
                };
            }
            ExprNode::Binary {
                op: op @ (BinOp::Eq | BinOp::StrEq | BinOp::Ne | BinOp::StrNe),
                left,
                right,
            } => {
                let truth = |expr: &ExprNode| {
                    expr.is_constant()
                        .then(|| eval_tcl_expr_with_policy(expr, &Env::new(), policy))
                        .flatten()
                        .and_then(|value| match value {
                            TclValue::Int(0) => Some(false),
                            TclValue::Int(1) => Some(true),
                            _ => None,
                        })
                };
                let equal = matches!(op, BinOp::Eq | BinOp::StrEq) == holds;
                for (tested, constant) in [(left, right), (right, left)] {
                    if let Some(truth) = truth(constant)
                        && self.is_boolean(tested)
                    {
                        return part(tested, truth == equal);
                    }
                }
            }
            ExprNode::Ternary {
                condition,
                true_branch,
                false_branch,
            } => {
                let branches = [true_branch, false_branch];
                if let [Some(met), Some(unmet)] =
                    branches.map(|branch| constant_condition(branch, policy))
                    && met != unmet
                {
                    return part(condition, holds == met);
                }
            }
            _ => {}
        }
        (constant_condition(expr, policy) != Some(!holds)).then(|| operand(expr, holds))
    }

    /// Whether `expr` has no value but 0 and 1.
    fn is_boolean(&self, expr: &ExprNode) -> bool {
        match expr {
            ExprNode::Unary {
                op: UnaryOp::Not | UnaryOp::WordNot,
                ..
            }
            | ExprNode::Binary {
                op:
                    BinOp::And
                    | BinOp::WordAnd
                    | BinOp::Or
                    | BinOp::WordOr
                    | BinOp::Eq
                    | BinOp::Ne
                    | BinOp::StrEq
                    | BinOp::StrNe
                    | BinOp::Lt
                    | BinOp::Le
                    | BinOp::Gt
                    | BinOp::Ge,
                ..
            } => true,
            ExprNode::Command { text, .. } => {
                let config = self.analyser.lexer_config();
                crate::existence_query::in_text(text, self.registry, config).is_some()
            }
            _ => false,
        }
    }

    /// What the value `definer` gives a constraint being `holds` says, where
    /// the parts of it decide that: a constant can outweigh what it asks of
    /// the read, or turn it round, and an error in a caught script discards
    /// it.
    fn value_admits(&self, value: &str, holds: bool, read: &Read, definer: &Definer) -> Says {
        let at = definer.start();
        let commands = value
            .strip_prefix('[')
            .and_then(|text| text.strip_suffix(']'))
            .map(|script| self.commands(script, 0));
        let Some([command]) = commands.as_deref() else {
            return Says::MayBeSet;
        };
        let (Some(spec), [head, body]) = (
            self.builtin(&command.texts[0], at),
            command.texts.as_slice(),
        ) else {
            return Says::MayBeSet;
        };
        if !self.is_verbatim(command, 1) {
            return Says::MayBeSet;
        }
        let truth = |set| {
            let value = |script: &str| self.queried(script, set, &read.names, definer);
            self.truth(command, at, &value)
        };
        if let (Some(set), Some(unset)) = (truth("1"), truth("0")) {
            return match (set == holds, unset == holds) {
                (true, true) => Says::Nothing,
                (false, true) => Says::Unset,
                _ => Says::MayBeSet,
            };
        }
        if spec.lowering_hook == Some(LoweringHookId::Catch) {
            let raises = matches!(
                self.script_leaves(body, at, 0),
                Some(ExactInvocationCompletion::Tcl(_))
            );
            return if raises && holds {
                Says::Nothing
            } else {
                Says::MayBeSet
            };
        }
        if !self
            .registry
            .call_traits(head, &[body])
            .contains(Traits::EXPR_CONCATENATES_ARGS)
        {
            return Says::MayBeSet;
        }
        let expr = crate::parse_expr_for_profile(body, self.registry.profile());
        self.condition(&expr, holds, 0, &|expr, holds| {
            let policy = FoldPolicy::from_registry(self.registry);
            if constant_condition(expr, policy) == Some(holds) {
                return Says::Nothing;
            }
            let text = expr_text(expr);
            match self.proves_unset(&text, holds, &read.names, at, &definer.namespace) {
                Some(true) => Says::Unset,
                _ => Says::MayBeSet,
            }
        })
        .unwrap_or(Says::MayBeSet)
    }

    /// What `script` gives where it asks whether one of `names` is set and the
    /// answer is `set`, or where nothing variable decides it.
    fn queried(
        &self,
        script: &str,
        set: &str,
        names: &[String],
        definer: &Definer,
    ) -> Option<String> {
        let (at, namespace) = (definer.start(), &definer.namespace);
        let word = format!("[{script}]");
        if self.proves_unset(&word, true, names, at, namespace) == Some(false) {
            return Some(set.to_owned());
        }
        let commands = self.commands(script, 0);
        let [command] = commands.as_slice() else {
            return None;
        };
        // A `return` gives a template its value.
        if self.leaves(command, at, 0)
            == Some(ExactInvocationCompletion::Tcl(CompletionCode::Return))
            && command.texts.len() == 2
            && let (value, true) = self.name_word(command, 1)
        {
            return Some(value.into_owned());
        }
        self.folded(&word, definer)
    }

    /// Whether the value of `command`, an `expr`, a template or a `catch` of
    /// an `expr`, is true once each bracket in it has the `value` of its
    /// script. `None` where that does not settle it.
    fn truth(
        &self,
        command: &SegmentedCommand,
        at: u32,
        value: &dyn Fn(&str) -> Option<String>,
    ) -> Option<bool> {
        let policy = FoldPolicy::from_registry(self.registry);
        let spec = self.builtin(command.texts.first()?, at)?;
        let [head, body] = command.texts.as_slice() else {
            return None;
        };
        let parse = |text: &str| crate::parse_expr_for_profile(text, self.registry.profile());
        if self.is_template(Some(spec), command) {
            let ended = self.template_end(body, at, 0).is_some();
            let text = self.filled(body, value).filter(|_| !ended)?;
            return constant_condition(&parse(&text), policy);
        }
        let is_expression = |head: &str, body: &str| {
            self.registry
                .call_traits(head, &[body])
                .contains(Traits::EXPR_CONCATENATES_ARGS)
        };
        // A string's brackets are its own.
        let expression = |body: &str| {
            let text = self.filled(body, value);
            text.filter(|_| !body.contains(['{', '"']))
                .map(|text| parse(&text))
        };
        if is_expression(head, body) {
            return constant_condition(&expression(body)?, policy);
        }
        if spec.lowering_hook != Some(LoweringHookId::Catch) {
            return None;
        }
        let commands = self.commands(body, 0);
        let [caught] = commands.as_slice() else {
            return None;
        };
        self.builtin(caught.texts.first()?, at)?;
        let [head, body] = caught.texts.as_slice() else {
            return None;
        };
        if !is_expression(head, body) || !self.is_verbatim(caught, 1) {
            return None;
        }
        let expr = expression(body)?;
        if eval_tcl_expr_with_policy(&expr, &Env::new(), policy).is_some() {
            Some(false)
        } else {
            divides_by_zero(&expr, &Env::new(), policy).then_some(true)
        }
    }

    /// `text` with each bracket replaced by the `value` of its script, if it
    /// substitutes nothing else.
    fn filled(&self, text: &str, value: &dyn Fn(&str) -> Option<String>) -> Option<String> {
        if text.contains(['$', '\\']) {
            return None;
        }
        let mut filled = String::new();
        let mut rest = text;
        for script in command_subst_texts_with_config(text, self.analyser.lexer_config()) {
            let bracket = format!("[{script}]");
            let (before, after) = rest.split_once(&bracket)?;
            filled.push_str(before);
            filled.push_str(&value(&script)?);
            rest = after;
        }
        Some(filled + rest)
    }

    /// What `expr`, over constraints' values, being `holds` says of `read`.
    fn compares(&self, expr: &ExprNode, holds: bool, read: &Read, at: u32) -> Says {
        let named = self.references(&expr_text(expr));
        let constraints: Vec<_> = named
            .iter()
            .filter_map(|(name, _)| constraint_of(name))
            .collect();
        if let (ExprNode::Var { .. }, [constraint]) = (expr, constraints.as_slice()) {
            return self.constraint(constraint, holds, read, at);
        }
        if let ExprNode::Binary {
            op: op @ (BinOp::Eq | BinOp::Ne),
            left,
            right,
        } = expr
            && let [first, second] = constraints.as_slice()
            && let numbers =
                [first, second].map(|name| name.starts_with(|c: char| c.is_ascii_digit()))
            && numbers[0] != numbers[1]
            && matches!(
                (&**left, &**right),
                (ExprNode::Var { .. }, ExprNode::Var { .. })
            )
        {
            // A number names a constraint too, one that does not hold.
            let constraint = if numbers[0] { second } else { first };
            return self.constraint(constraint, holds != (*op == BinOp::Eq), read, at);
        }
        let may = constraints.iter().any(|constraint| {
            [true, false]
                .into_iter()
                .any(|holds| self.constraint(constraint, holds, read, at) == Says::MayBeSet)
        });
        if may { Says::MayBeSet } else { Says::Nothing }
    }

    /// What the expression `text`, over anything, being `holds` says of `read`.
    fn evaluates(&self, text: &str, holds: bool, read: &Read, at: u32, depth: u32) -> Says {
        let namespace = self.namespace_at(at);
        let about = !read.local || read.substituted;
        if about && self.proves_unset(text, holds, &read.names, at, &namespace) == Some(true) {
            return Says::Unset;
        }
        let mut uses = Uses::default();
        self.expression_uses(text, &namespace, at, 0, &mut uses);
        let at_use = if self.is_deferred(at) { u32::MAX } else { at };
        let held = Read {
            names: read.names.clone(),
            local: read.local,
            substituted: false,
        };
        // `-constraints $c` is guarded by whatever constraints `c` may name.
        for variable in &uses.names.clone() {
            for value in self.constraints_in(variable, at_use) {
                if self.admits(&value, holds, &held, at, depth + 1) == Says::MayBeSet {
                    return Says::MayBeSet;
                }
            }
        }
        let uses = Rc::new(uses);
        let concerned = if read.local && !about {
            // It is about the global of that name. If nothing sets that, the
            // test does not run.
            let unset = |name: &String| self.writers_before(name, u32::MAX).is_empty();
            read.names.iter().all(unset)
                && self
                    .closure(vec![(uses, at_use)], None)
                    .concern(&read.names)
        } else if read.local {
            self.frame_rests_on(vec![(uses, at)], self.procedure_at(at), read)
        } else {
            self.closure(vec![(uses, at_use)], None)
                .concern(&read.names)
        };
        if concerned {
            Says::MayBeSet
        } else {
            Says::Nothing
        }
    }

    /// What `constraint` holding (or, not `holds`, failing) says of `read`,
    /// from the registrations that may be in force at `at`.
    fn constraint(&self, constraint: &str, holds: bool, read: &Read, at: u32) -> Says {
        let index = self.index();
        let deferred = self.is_deferred(at);
        let registrations = self.registrations(constraint, at, deferred);
        let element = containers(&read.names[0]).count() > 1;
        let destroyed = |after: u32| {
            !(deferred || read.local)
                && containers(&read.names[0])
                    .filter_map(|name| index.by_variable.get(name))
                    .flatten()
                    .any(|&id| {
                        let definer = &index.definers[id];
                        (definer.role == Role::Destroyer
                            || (definer.role == Role::Reducer && element))
                            && definer.is_sure()
                            && (after..at).contains(&definer.start())
                    })
        };
        let policy = FoldPolicy::from_registry(self.registry);
        let procedure = read.local.then(|| self.procedure_at(at)).flatten();
        let says: Vec<_> = registrations
            .iter()
            .map(|&(id, value)| {
                let definer = &index.definers[id];
                // One made elsewhere is not about a procedure's own variable.
                let about = !read.local
                    || (procedure.is_some() && index.procedure_of(definer.scope) == procedure);
                if destroyed(definer.start()) {
                    return Says::Nothing;
                }
                if let Some(value) = value {
                    let expr =
                        crate::parse_expr_for_profile(unbraced(value), self.registry.profile());
                    match constant_condition(&expr, policy) {
                        // A constraint that never holds admits no script.
                        Some(value) if definer.is_sure() => {
                            return if value == holds || registrations.len() > 1 {
                                Says::Nothing
                            } else {
                                Says::MayBeSet
                            };
                        }
                        _ => {}
                    }
                    if about
                        && self.proves_unset(value, holds, &read.names, at, &definer.namespace)
                            == Some(true)
                        && !index.dynamic.iter().any(|&(_, computed)| computed == id)
                    {
                        return Says::Unset;
                    }
                    if !read.local && definer.is_sure() {
                        let says = self.value_admits(value, holds, read, definer);
                        if says != Says::MayBeSet {
                            return says;
                        }
                    }
                }
                let concerned = if read.local {
                    about && self.frame_rests_on(self.frame_uses(id), procedure, read)
                } else {
                    self.definer_rests_on(id).concern(&read.names)
                };
                if concerned {
                    Says::MayBeSet
                } else {
                    Says::Nothing
                }
            })
            .collect();
        if says.contains(&Says::MayBeSet) {
            Says::MayBeSet
        } else {
            Says::any(&says)
        }
    }

    /// Whether `value`, a command or an `expr` of a condition, being `holds`
    /// proves `name` unset. `None` where it says nothing of `name`.
    fn proves_unset(
        &self,
        value: &str,
        holds: bool,
        name: &[String],
        at: u32,
        namespace: &str,
    ) -> Option<bool> {
        let config = self.analyser.lexer_config();
        let mut text = unbraced(value).to_owned();
        if let Some(script) = value
            .strip_prefix('[')
            .and_then(|text| text.strip_suffix(']'))
            && let [command] = self.commands(script, 0).as_slice()
            && let [head, body] = command.texts.as_slice()
            && self
                .registry
                .get(head)
                .is_some_and(|spec| spec.traits.contains(Traits::EXPR_CONCATENATES_ARGS))
        {
            text.clone_from(body);
        }
        let expr = crate::parse_expr_for_profile(&text, self.registry.profile());
        let trusted = |head: &str| {
            matches!(
                self.analyser.head_identities.verdict_at(head, at),
                HeadVerdict::Builtin(_)
            )
        };
        let edges = condition_edge_facts(
            &expr,
            ConditionReading {
                registry: self.registry,
                config,
                policy: FoldPolicy::from_registry(self.registry),
                trusted: &trusted,
            },
        );
        let edge = if holds { edges.on_true } else { edges.on_false };
        edge.iter().find_map(|fact| match fact {
            PlaceFact {
                place,
                fact: FactView::Domain(DomainFact::Existence(fact)),
                ..
            } if containers(&name[0]).any(|name| name == identities(place, true, namespace).0) => {
                Some(*fact == Existence::Unbound)
            }
            _ => None,
        })
    }

    /// Whether `at` is in a procedure, which runs after what the document says
    /// anywhere.
    fn is_deferred(&self, at: u32) -> bool {
        let mut deferred = self.cache.deferred.borrow_mut();
        *deferred.entry(at).or_insert_with(|| {
            self.index().definers.iter().any(|definer| {
                definer.role == Role::Procedure
                    && definer.command.as_range().contains(&(at as usize))
            })
        })
    }

    /// The registrations of `constraint` that may be in force at `at`, or,
    /// `deferred`, at any time.
    fn registrations(&self, constraint: &str, at: u32, deferred: bool) -> Vec<Registration<'a>> {
        let index = self.index();
        let computed = index
            .dynamic
            .iter()
            .filter_map(|(word, id)| Some((*id, self.spells(word, *id, constraint)?)));
        let named = index.constraints.get(constraint).into_iter().flatten();
        let mut unsure = FxHashSet::default();
        let direct: Vec<_> = named.map(|&id| (id, true)).chain(computed).collect();
        let direct = direct.into_iter().filter_map(|(id, sure)| {
            if !sure {
                unsure.insert(id);
            }
            let Role::Constraint(Some(value)) = index.definers[id].role else {
                return None;
            };
            let value = self.slice(value);
            // In a quoted script, its quotes are escaped.
            let quoted = value
                .strip_prefix("\\\"")
                .and_then(|value| value.strip_suffix("\\\""));
            Some((id, Some(quoted.unwrap_or(value))))
        });
        // A procedure given the name may be the one that registers it.
        let through = index
            .by_variable
            .get(&qualify("::", constraint))
            .into_iter()
            .flatten()
            .filter(|&&id| {
                let caller = index.definers[id].caller.as_ref();
                caller.is_some_and(|call| index.registers(call))
            })
            .map(|&id| (id, None));
        let mut found: Vec<_> = direct
            .chain(through)
            .filter(|&(id, value)| {
                let command = index.definers[id].command;
                let ran = if value.is_some() {
                    command.end() <= at
                } else {
                    command.start() < at
                };
                (deferred || ran) && !self.is_ruled_out(index.definers[id].scope)
            })
            .collect();
        found.sort_unstable_by_key(|&(id, _)| index.definers[id].order);
        if deferred && let Some(procedure) = self.procedure_at(at) {
            // One the procedure is certain to make before replaces the rest.
            let here = |id: usize| index.procedure_of(index.definers[id].scope) == Some(procedure);
            let last = found.iter().rfind(|&&(id, value)| {
                let definer = &index.definers[id];
                let made = definer.is_sure_there() && definer.command.end() <= at;
                here(id) && made && value.is_some() && !unsure.contains(&id)
            });
            if let Some(&(last, _)) = last {
                let replaced = index.definers[last].command.end();
                found.retain(|&(id, _)| {
                    let scope = index.definers[id].scope;
                    if here(id) {
                        index.reaches_there(id, Some(last), at)
                    } else {
                        index.is_deferred(scope) && self.may_be_called(scope, replaced, at)
                    }
                });
            }
        }
        if !deferred && let Some((last, replaced)) = self.last_called(&found, &unsure, at) {
            let after = |id: usize| {
                let (made, last) = (&index.definers[id], &index.definers[last]);
                if index.is_deferred(made.scope) {
                    let same = index.procedure_of(made.scope) == index.procedure_of(last.scope);
                    (same && made.order >= last.order)
                        || self.may_be_called(made.scope, replaced, at)
                } else {
                    made.command.start() >= replaced
                }
            };
            found.retain(|&(id, _)| after(id));
        }
        if !deferred
            && let Some(last) = found.iter().rposition(|&(id, value)| {
                index.definers[id].is_sure() && value.is_some() && !unsure.contains(&id)
            })
        {
            let replaced = index.definers[found[last].0].command.end();
            let mut place = 0..;
            found.retain(|&(id, _)| {
                let (place, scope) = (place.next(), index.definers[id].scope);
                if index.is_deferred(scope) {
                    self.may_be_called(scope, replaced, at)
                } else {
                    place >= Some(last)
                }
            });
        }
        found
    }

    /// The last registration of `found` that a procedure makes whenever it is
    /// called, by the last call certain to be made, and where that ends.
    fn last_called(
        &self,
        found: &[Registration<'_>],
        unsure: &FxHashSet<usize>,
        at: u32,
    ) -> Option<(usize, u32)> {
        let index = self.index();
        found
            .iter()
            .filter(|(id, value)| {
                value.is_some() && !unsure.contains(id) && index.definers[*id].is_sure_there()
            })
            .filter_map(|&(id, _)| {
                let procedure = index.procedure_of(index.definers[id].scope)?;
                let ends = index.calls.iter().filter(|(call, end)| {
                    *end <= at && index.called(call).into_iter().eq([procedure])
                });
                Some((id, ends.map(|&(_, end)| end).max()?))
            })
            .max_by_key(|&(id, end)| (end, index.definers[id].order))
    }

    /// Whether `scope` is in a procedure, method or lambda the document may run
    /// from `from` to `to`: anything but a procedure whose name it does not
    /// call there. Another procedure may call it at any time, as may whatever
    /// is given its name.
    fn may_be_called(&self, scope: Option<usize>, from: u32, to: u32) -> bool {
        let index = self.index();
        let repeats = |place: u32| {
            index.scopes.iter().any(|scope| {
                let command = scope.command.as_range();
                command.contains(&(place as usize)) && command.contains(&(to as usize))
            })
        };
        std::iter::successors(scope, |&scope| index.scopes[scope].parent).all(|scope| {
            let calls = self.calls(index.scopes[scope].command);
            calls.as_ref().as_ref().is_none_or(|calls| {
                calls.iter().any(|&place| {
                    self.is_deferred(place)
                        || !self.starts_command(place)
                        || (place >= from && (place < to || repeats(place)))
                })
            })
        })
    }

    /// Whether the name at `place` is plainly a command's first word.
    fn starts_command(&self, place: u32) -> bool {
        let before = &self.analyser.source[..place as usize];
        let before = before.trim_end_matches(|c: char| c.is_alphanumeric() || "_:".contains(c));
        let before = before.trim_end_matches([' ', '\t']);
        before.is_empty() || before.ends_with(['\n', ';', '['])
    }

    /// Where the document spells the name of the procedure `command` defines,
    /// outside it. `None` of any other command, or one Tcl runs unasked.
    fn calls(&self, command: Span) -> Rc<Option<Vec<u32>>> {
        let mut called = self.cache.called.borrow_mut();
        let calls = called
            .entry(command.start())
            .or_insert_with(|| Rc::new(self.spelled_calls(command)));
        Rc::clone(calls)
    }

    fn spelled_calls(&self, command: Span) -> Option<Vec<u32>> {
        let index = self.index();
        let (name, _) = index.procedure_tails.iter().find(|(_, ids)| {
            ids.iter()
                .any(|&id| index.definers[id].command.start() == command.start())
        })?;
        // One of a built-in's name, or `unknown`.
        if self.registry.get(name).is_some() {
            return None;
        }
        let inside = command.as_range();
        let part = |byte: Option<&u8>| {
            byte.is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
        };
        let source = &self.analyser.source;
        let bytes = source.as_bytes();
        let spelled = source.match_indices(name.as_str()).filter(|&(at, _)| {
            !inside.contains(&at)
                && !part(at.checked_sub(1).and_then(|before| bytes.get(before)))
                && !part(bytes.get(at + name.len()))
        });
        Some(
            spelled
                .filter_map(|(at, _)| u32::try_from(at).ok())
                .collect(),
        )
    }

    /// Whether a condition over variables that each hold the one value the
    /// document gives them keeps `scope`, or one around it, from running.
    fn is_ruled_out(&self, scope: Option<usize>) -> bool {
        let Some(id) = scope else {
            return false;
        };
        if let Some(&known) = self.cache.ruled_out.borrow().get(&id) {
            return known;
        }
        let index = self.index();
        let scope = &index.scopes[id];
        let at = scope.command.start();
        let policy = FoldPolicy::from_registry(self.registry);
        let truth = |text: &str| {
            let mut env = Env::new();
            for (name, literal) in self.references(text) {
                let value = self.only_value(&identities(&name, literal, &scope.namespace).0, at)?;
                env.insert(name, EnvValue::Str(value));
            }
            let expr = crate::parse_expr_for_profile(text, self.registry.profile());
            eval_tcl_expr_with_policy(&expr, &env, policy).map(|value| value.is_truthy())
        };
        let ruled_out = !index.is_deferred(Some(id))
            && scope.word.is_some_and(|word| {
                let commands = self.commands(self.slice(scope.command), 0);
                let Some([head, args @ ..]) = commands.first().map(|it| it.texts.as_slice()) else {
                    return false;
                };
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                let never = self
                    .settled_by(self.builtin(head, at), head, &args, &truth)
                    .0;
                never.iter().any(|&argument| argument + 1 == word)
            });
        let ruled_out = ruled_out || self.is_ruled_out(scope.parent);
        self.cache.ruled_out.borrow_mut().insert(id, ruled_out);
        ruled_out
    }

    /// The value the global `name` is certain to have at `at`: what one command
    /// gives it, where nothing since may write a variable it does not spell.
    fn only_value(&self, name: &str, at: u32) -> Option<String> {
        let [id] = self.writers_before(name, at)[..] else {
            return None;
        };
        let definer = &self.index().definers[id];
        let sure = definer.is_sure() && definer.overwrites && !definer.loops && !definer.links;
        if !sure || definer.command.end() > at || !self.is_literal(id) {
            return None;
        }
        let between = self.slice(Span::new(definer.command.end(), at));
        let mut uses = Uses::default();
        self.script_uses(between, &definer.namespace, at, 0, &mut uses);
        let other = [&uses.written, &uses.linked];
        if uses.unspelled != Unspelled::No || other.iter().any(|names| names.contains(name)) {
            return None;
        }
        let (command, operands) = self.operands(id)?;
        let [value] = operands[..] else {
            return None;
        };
        Some(self.name_word(&command, value + 1).0.into_owned())
    }

    /// Whether the computed name `word` of registration `id` is certain to be
    /// `constraint`. `None` if it cannot be.
    fn spells(&self, word: &str, id: usize, constraint: &str) -> Option<bool> {
        let index = self.index();
        let definer = &index.definers[id];
        if !index.is_deferred(definer.scope)
            && let Some(name) = self.folded(word, definer)
        {
            return (name == constraint).then_some(true);
        }
        let literal = word.find(['$', '[', '\\']).unwrap_or(word.len());
        let (prefix, computed) = word.split_at(literal);
        let rest = constraint.strip_prefix(prefix)?;
        let forms = self.references(computed);
        let [(form, literal)] = forms.as_slice() else {
            return Some(false);
        };
        let bare = computed
            .trim_start_matches(['$', '{'])
            .trim_end_matches('}');
        if bare != form || index.is_deferred(definer.scope) {
            return Some(false);
        }
        let (own, fallback) = identities(form, *literal, &definer.namespace);
        let mut values = FxHashSet::default();
        for name in std::iter::once(own).chain(fallback) {
            for id in self.writers_before(&name, definer.outer) {
                if !self.is_literal(id) {
                    return Some(false);
                }
                values.extend(self.words_of(id).into_iter().map(|(word, _)| word));
            }
        }
        (values.is_empty() || values.contains(rest)).then_some(values.len() == 1)
    }

    /// What the word `word`, one command in brackets, is where no variable
    /// decides it.
    fn folded(&self, word: &str, definer: &Definer) -> Option<String> {
        let script = word.strip_prefix('[')?.strip_suffix(']')?;
        crate::const_subst::ConstSubstCtx {
            registry: self.registry,
            resolution_namespace: &definer.namespace,
            version: self.analyser.profile.const_fold_version(),
            defining_class: None,
            trusts: &|name| self.builtin(name, definer.start()).is_some(),
            lookup_var: &|_| None,
            availability: None,
            source_encoding: self.analyser.source_encoding,
        }
        .fold_cmd_subst(script)
    }

    /// The arguments of `definer` other than its scripts and what it writes,
    /// and the command itself.
    fn operands(&self, id: usize) -> Option<(SegmentedCommand, Vec<usize>)> {
        let definer = &self.index().definers[id];
        let command = self
            .commands(self.slice(definer.command), 0)
            .into_iter()
            .next()?;
        let head = command.texts.first()?;
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let mut others = self
            .registry
            .arg_indices_for_role(head, &args, ArgRole::Body);
        if definer.caller.is_none() {
            others.extend(self.written(head, &args));
        }
        let operands = (0..args.len())
            .filter(|index| !others.contains(index))
            .collect();
        Some((command, operands))
    }

    /// The words of the lists `definer` spells, each with whether it is
    /// literal.
    fn words_of(&self, id: usize) -> Vec<(String, bool)> {
        let rules = WordValueRules::of_profile(self.registry.profile());
        let Some((command, operands)) = self.operands(id) else {
            return Vec::new();
        };
        operands
            .into_iter()
            .flat_map(|index| {
                let (list, literal) = self.name_word(&command, index + 1);
                let words = rules.split_list_tolerant(&list).into_iter();
                words
                    .map(|word| (word.trim_matches(['[', ']', '"']).to_owned(), literal))
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// Whether what `definer` writes is in the words it spells.
    fn is_literal(&self, id: usize) -> bool {
        let Some((command, operands)) = self.operands(id) else {
            return false;
        };
        let head = &command.texts[0];
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let copies = self
            .builtin(head, self.index().definers[id].start())
            .is_some_and(|spec| {
                spec.assigns_variable_at.is_some()
                    && !spec.traits.contains(Traits::READS_BEFORE_WRITE)
            });
        let loops = !self
            .registry
            .arg_indices_for_role(head, &args, ArgRole::LoopVarList)
            .is_empty();
        (copies || loops)
            && operands
                .iter()
                .all(|&index| self.name_word(&command, index + 1).1)
    }

    /// The variables whose names the variable `holder` may hold at `at`.
    fn named_in(&self, holder: &str, at: u32) -> Uses {
        let index = self.index();
        let mut uses = Uses::default();
        for id in self.writers_before(holder, at) {
            let definer = &index.definers[id];
            for (word, literal) in self.words_of(id) {
                if !literal && is_dynamic_word(&word) {
                    self.named_by(&word, &definer.namespace, &mut uses);
                } else if literal || is_constraint_name(&word) {
                    let name = (&*word, literal);
                    self.use_variable(name, &definer.namespace, definer.start(), &mut uses);
                }
            }
        }
        uses
    }

    /// The constraint expressions `variable` may hold at `at`: a whole value
    /// where a command spells it, or else each constraint it names.
    fn constraints_in(&self, variable: &str, at: u32) -> Vec<String> {
        let index = self.index();
        let mut found = Vec::new();
        for id in self.writers_before(variable, at) {
            let whole = (!index.definers[id].loops && self.is_literal(id))
                .then(|| self.operands(id))
                .flatten();
            if let Some((command, operands)) = whole
                && let [value] = operands.as_slice()
            {
                found.push(self.name_word(&command, *value + 1).0.into_owned());
            } else {
                let words = self.words_of(id).into_iter().map(|(word, _)| word);
                found.extend(words.filter(|word| index.constraints.contains_key(word)));
            }
        }
        found
    }

    /// The variables `definer`, and whatever decides whether it runs, use.
    fn definer_rests_on(&self, id: usize) -> Rc<Names> {
        if let Some(names) = self.cache.rests_on.borrow().get(&id) {
            return Rc::clone(names);
        }
        let names = Rc::new(self.closure(Vec::new(), Some(id)));
        self.cache
            .rests_on
            .borrow_mut()
            .insert(id, Rc::clone(&names));
        names
    }

    /// Whether what `procedure` runs, given what some of it `uses`, rests on the
    /// variable of its own that `read` is of.
    fn frame_rests_on(
        &self,
        mut uses: Vec<(Rc<Uses>, u32)>,
        procedure: Option<usize>,
        read: &Read,
    ) -> bool {
        let index = self.index();
        let mut seen = FxHashSet::default();
        while let Some((used, at)) = uses.pop() {
            let mut names = Names::default();
            for name in used.names.difference(&used.global) {
                if base(name) != name {
                    names.arrays.insert(base(name).to_owned());
                }
                names.exact.insert(name.clone());
                let writers = index.writers(name).filter(|&id| {
                    let scope = index.definers[id].scope;
                    index.is_local(scope) && index.procedure_of(scope) == procedure
                });
                let writers: Vec<_> = writers.collect();
                let last = index.last_there(writers.iter().copied(), at);
                for id in writers {
                    if index.reaches_there(id, last, at) && seen.insert(id) {
                        uses.extend(self.frame_uses(id));
                    }
                }
            }
            if names.concern(&read.names) {
                return true;
            }
        }
        false
    }

    /// What definer `id` of a procedure's body uses in the procedure's frame,
    /// and what decides there whether it runs.
    /// Each comes with the start of the command that uses it.
    fn frame_uses(&self, id: usize) -> Vec<(Rc<Uses>, u32)> {
        let index = self.index();
        let definer = &index.definers[id];
        let around = std::iter::successors(definer.scope, |&scope| index.scopes[scope].parent)
            .map(|scope| &index.scopes[scope])
            .take_while(|scope| index.is_local(scope.parent))
            .filter(|scope| !scope.always_runs())
            .map(|around| {
                let skip = Skip::Body(around.word);
                let uses = self.span_uses(around.command, skip, false, &around.namespace);
                (uses, around.command.start())
            });
        let own = self.span_uses(definer.command, Skip::Defined, false, &definer.namespace);
        std::iter::once((own, definer.start()))
            .chain(around)
            .collect()
    }

    /// The definer of the innermost procedure `at` is in.
    fn procedure_at(&self, at: u32) -> Option<usize> {
        let definers = self.index().definers.iter().enumerate();
        definers
            .filter(|(_, definer)| {
                definer.role == Role::Procedure
                    && definer.command.as_range().contains(&(at as usize))
            })
            .max_by_key(|(_, definer)| definer.start())
            .map(|(id, _)| id)
    }

    /// The names of `work`, uses each made by a command of the document that
    /// starts by its offset, and of the definers they lead to.
    fn closure(&self, mut work: Vec<(Rc<Uses>, u32)>, from: Option<usize>) -> Names {
        let index = self.index();
        let mut names = Names::default();
        let mut scopes = FxHashSet::default();
        let mut seen = FxHashSet::default();
        let mut held = FxHashSet::default();
        // The latest use of each name.
        let mut latest: FxHashMap<String, u32> = FxHashMap::default();
        if let Some(id) = from {
            let at = index.runs_at(id);
            seen.insert((id, at));
            self.definer_uses(id, at, &mut scopes, &mut work);
        }
        while let Some((uses, at)) = work.pop() {
            for Passed {
                call,
                given: passed,
                ..
            } in &uses.passed
            {
                if self.reaches_caller(call) {
                    work.push((Rc::clone(passed), at));
                }
            }
            for call in &uses.commands {
                for id in index.called_at(call, at) {
                    if seen.insert((id, at)) {
                        self.definer_uses(id, at, &mut scopes, &mut work);
                    }
                }
            }
            for constraint in &uses.constraints {
                for (id, _) in self.registrations(constraint, at, at == u32::MAX) {
                    if seen.insert((id, at)) {
                        self.definer_uses(id, at, &mut scopes, &mut work);
                    }
                }
            }
            for holder in &uses.named_by {
                if held.insert((holder.clone(), at)) {
                    work.push((Rc::new(self.named_in(holder, at)), at));
                }
            }
            for name in &uses.names {
                if latest.get(name).is_some_and(|&latest| latest >= at) {
                    continue;
                }
                latest.insert(name.clone(), at);
                for id in self.writers_before(name, at) {
                    let at = index.runs_at(id);
                    if seen.insert((id, at)) {
                        self.definer_uses(id, at, &mut scopes, &mut work);
                    }
                }
                let array = base(name);
                if array != name {
                    names.arrays.insert(array.to_owned());
                }
                names.exact.insert(name.clone());
            }
        }
        names
    }

    /// The writers whose value `name` may hold in the document's command that
    /// starts at `at`.
    fn writers_before(&self, name: &str, at: u32) -> Vec<usize> {
        let index = self.index();
        let replaced = index
            .by_variable
            .get(name)
            .into_iter()
            .flatten()
            .map(|&id| &index.definers[id])
            .filter(|definer| {
                at != u32::MAX
                    && ((definer.is_sure() && definer.overwrites && definer.outer < at)
                        || (definer.loops && definer.start() == at))
            })
            .max_by_key(|definer| definer.order);
        index
            .writers(name)
            .filter(|&id| {
                let definer = &index.definers[id];
                let since = replaced.map_or(0, Definer::start);
                let holds = if index.is_local(definer.scope) {
                    self.is_shared(id, name) && self.may_be_called(definer.scope, since, at)
                } else {
                    replaced.is_none_or(|replaced| replaced.order <= definer.order)
                };
                definer.outer <= at
                    && holds
                    && definer
                        .caller
                        .as_ref()
                        .is_none_or(|call| self.reaches_caller(call))
            })
            .collect()
    }

    /// Whether what writer `id` of a procedure's body gives `name` outlives the
    /// call: the name is qualified, or the body links it.
    fn is_shared(&self, id: usize, name: &str) -> bool {
        let index = self.index();
        let definer = &index.definers[id];
        let around = index.procedure_of(definer.scope);
        index.qualified.contains(&id)
            || around.is_some_and(|around| {
                let around = &index.definers[around];
                let uses = self.span_uses(around.command, Skip::Defined, true, &around.namespace);
                containers(name).any(|name| uses.names.contains(name))
            })
    }

    /// Whether `head`, called at `at`, is a procedure of the document.
    pub(super) fn defines(&self, head: &str, at: u32) -> bool {
        let call = (self.namespace_at(at), head.to_owned());
        !self.index().called(&call).is_empty()
    }

    /// Whether `head`, called at `at`, is a procedure of the document that may
    /// use a variable its caller has.
    pub(super) fn procedure_reaches_caller(&self, head: &str, at: u32) -> bool {
        let call = (self.namespace_at(at), head.to_owned());
        !self.index().called(&call).is_empty() && self.reaches_caller(&call)
    }

    /// Whether `call` may use a variable its caller has. One the document does
    /// not define may.
    fn reaches_caller(&self, call: &Call) -> bool {
        if let Some(&reaches) = self.cache.reaching.borrow().get(call) {
            return reaches;
        }
        let index = self.index();
        let mut seen: FxHashSet<Call> = FxHashSet::default();
        let mut calls = vec![call.clone()];
        let mut reaches = false;
        while let Some(call) = calls.pop().filter(|_| !reaches) {
            let called = index.called(&call);
            reaches = called.is_empty();
            for id in called {
                let definer = &index.definers[id];
                let uses = self.span_uses(definer.command, Skip::Defined, true, &definer.namespace);
                reaches |= uses.reaches_frame;
                for call in &uses.commands {
                    if seen.insert(call.clone()) {
                        calls.push(call.clone());
                    }
                }
            }
        }
        self.cache
            .reaching
            .borrow_mut()
            .insert(call.clone(), reaches);
        reaches
    }

    /// Add to `work` what `definer` uses at `at`, and what decides whether it
    /// runs, in the scripts around it that `scopes` does not already hold.
    fn definer_uses(
        &self,
        id: usize,
        at: u32,
        scopes: &mut FxHashSet<usize>,
        work: &mut Vec<(Rc<Uses>, u32)>,
    ) {
        let index = self.index();
        let definer = &index.definers[id];
        let uses = self.span_uses(
            definer.command,
            Skip::Defined,
            definer.role == Role::Procedure || index.is_local(definer.scope),
            &definer.namespace,
        );
        work.push((uses, at));
        let mut scope = definer.scope;
        while let Some(around) = scope.filter(|&around| scopes.insert(around)) {
            let around = &index.scopes[around];
            if !around.always_runs() {
                let uses = self.span_uses(
                    around.command,
                    Skip::Body(around.word),
                    index.is_local(around.parent),
                    &around.namespace,
                );
                work.push((uses, at));
            }
            scope = around.parent;
        }
    }

    /// What the command at `command`, less its word `skip`, uses.
    fn span_uses(&self, command: Span, skip: Skip, local: bool, namespace: &Rc<str>) -> Rc<Uses> {
        if let Some(uses) = self
            .cache
            .uses
            .borrow()
            .get(&(command.start(), skip, local))
        {
            return Rc::clone(uses);
        }
        let mut found = Uses::default();
        for words in self.commands(self.slice(command), 0) {
            self.command_uses(
                &words,
                Some(skip),
                namespace,
                command.start(),
                0,
                &mut found,
            );
        }
        if local && !found.shifts_frame {
            found.keep_global();
        }
        let found = Rc::new(found);
        self.cache
            .uses
            .borrow_mut()
            .insert((command.start(), skip, local), Rc::clone(&found));
        found
    }

    fn command_uses(
        &self,
        command: &SegmentedCommand,
        skip: Option<Skip>,
        namespace: &Rc<str>,
        at: u32,
        depth: u32,
        uses: &mut Uses,
    ) {
        let Some(head) = command.texts.first() else {
            return;
        };
        let spec = self.builtin(head, at);
        let has = |bit| spec.is_some_and(|spec| spec.traits.contains(bit));
        // A definition inside another script runs nothing of its body.
        if skip.is_none() && has(Traits::DEFINES_PROCEDURE) {
            return;
        }
        self.head_uses(spec, command, namespace, (at, depth), uses);
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let role = |role| self.registry.arg_indices_for_role(head, &args, role);
        let bodies = role(ArgRole::Body);
        let written = self.written(head, &args);
        let never = self.never_run(spec, head, &args);
        self.written_uses(command, (&written, &never), namespace, uses);
        // What a definer writes, or a loop binds, is not what it rests on.
        let bound = |index: usize| skip.is_some() && written.contains(&(index - 1));
        let left_out: &[usize] = if skip.is_some() { &written } else { &[] };
        self.named_uses(spec, command, &args, left_out, (namespace, at), uses);
        // `global x`, `info vars x`.
        let (links, own_only) = self.links(command);
        uses.reaches_frame |= links && !own_only;
        let globals = global_scope_alias_local_indices(self.registry, head, command.args());
        let takes_names = links
            || self
                .registry
                .call_traits(head, &args)
                .contains(Traits::CURRENT_FRAME_INTROSPECTION);
        let inner = self.inner_namespace(namespace, head, &args);
        let evaluated = self.evaluated(spec, head, &args);
        let substituted = spec.and_then(|_| self.registry.substitutions_performed(head, &args));
        let lambdas = role(ArgRole::LambdaLiteral);
        let expressions = spec.map_or_default(|_| role(ArgRole::Expr));
        let list = spec.and_then(|_| self.case_list(head, &args));
        if has(Traits::EVALUATES_IN_SHIFTED_FRAME)
            && let Some(&first) = bodies.first()
        {
            self.split_script_uses(command, first + 1, &inner, (at, depth), uses);
        }
        let mut passed = Uses::default();
        for (index, text) in command.texts.iter().enumerate().skip(1) {
            // Of an enclosing command, only the words beside its scripts decide
            // whether the script runs and over what.
            let body = bodies.contains(&(index - 1));
            match skip {
                _ if bound(index) => continue,
                Some(Skip::Defined)
                    if spec.is_some() && written.is_empty() && index == 1 && lambdas.is_empty() =>
                {
                    continue;
                }
                Some(Skip::Body(word)) if Some(index) == word || body => continue,
                Some(Skip::Body(_)) if spec.is_none() => {
                    self.list_uses(text, namespace, at, &mut passed);
                }
                _ => {}
            }
            let braced = is_braced(command, index);
            let (name, literal) = self.name_word(command, index);
            uses.reach_unspelled(body && !literal);
            if spec.is_none() && is_constraint_name(&name) {
                self.use_name(&name, namespace, at, &mut passed);
            } else if !literal && (spec.is_none() || takes_names) {
                let uses = if spec.is_none() {
                    &mut passed
                } else {
                    &mut *uses
                };
                uses.reaches_frame |= takes_names;
                uses.link_computed(links && !own_only);
                self.named_by(text, namespace, uses);
            } else if takes_names {
                let global = globals.contains(&(index - 1));
                if links && !own_only {
                    let (own, fallback) = identities(&name, literal, namespace);
                    uses.linked.extend(fallback.into_iter().chain([own]));
                }
                Self::link_uses((name.clone(), literal), namespace, global, own_only, uses);
            }
            if spec.is_none() && braced {
                self.script_uses(text, namespace, at, depth + 1, &mut passed);
            } else if body {
                if !never.contains(&(index - 1)) {
                    let case = list.as_ref().filter(|(list, _)| *list == index - 1);
                    let case = case.map(|(_, case)| case);
                    let frame = (&inner, self.runs_globally(head, &args));
                    self.body_uses(text, case, frame, (at, depth + 1), uses);
                }
            } else if spec.is_some() && braced && lambdas.contains(&(index - 1)) {
                self.lambda_uses(text, at, depth + 1, uses);
            } else if let Some(kinds) = substituted.filter(|_| literal) {
                self.template_uses(&name, kinds, (namespace, at), depth, uses);
            } else if literal && expressions.contains(&(index - 1)) {
                if !never.contains(&(index - 1)) {
                    self.expression_uses(&name, namespace, at, depth, uses);
                }
            } else if !braced || evaluated.contains(&(index - 1)) {
                self.text_uses(text, namespace, at, depth, uses);
            }
        }
        if spec.is_none() {
            let literal = (1..command.texts.len()).all(|index| self.name_word(command, index).1);
            uses.pass((Rc::clone(namespace), head.clone()), passed, literal);
        }
    }

    /// What `command` uses whatever its words are.
    fn head_uses(
        &self,
        spec: Option<&CommandSpec>,
        command: &SegmentedCommand,
        namespace: &Rc<str>,
        (at, depth): (u32, u32),
        uses: &mut Uses,
    ) {
        let head = &command.texts[0];
        let has = |bit| spec.is_some_and(|spec| spec.traits.contains(bit));
        if spec.is_none() {
            self.text_uses(head, namespace, at, depth, uses);
            uses.commands.insert((Rc::clone(namespace), head.clone()));
        }
        if let Some(constraint) = spec.and_then(|spec| constraint_read(spec, command.args())) {
            uses.constraints.insert(constraint.to_owned());
        }
        uses.shifts_frame |= has(Traits::EVALUATES_IN_SHIFTED_FRAME);
        uses.reaches_frame |= has(Traits::EVALUATES_IN_SHIFTED_FRAME);
        uses.reach_unspelled(has(Traits::SOURCES_FILE));
    }

    /// Whether `command` links variables, and whether only to the namespace's
    /// own.
    fn links(&self, command: &SegmentedCommand) -> (bool, bool) {
        let head = &command.texts[0];
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let links = is_scope_alias_call(self.registry, head, command.args());
        let cells = self
            .registry
            .arg_indices_for_role(head, &args, ArgRole::VarCell);
        (links, links && cells.is_empty())
    }

    /// Whether all `command` does is link or declare variables.
    fn only_links(&self, command: &SegmentedCommand) -> bool {
        if command.texts.is_empty() {
            return false;
        }
        let (head, args) = (&command.texts[0], command.args());
        let (links, own_only) = self.links(command);
        links
            && (!own_only
                || args.len() == 1
                || !global_scope_alias_local_indices(self.registry, head, args).is_empty())
    }

    /// Record the variables of another frame `command` may write by the names
    /// at `written`, when its bodies at `never` do not run.
    fn written_uses(
        &self,
        command: &SegmentedCommand,
        (written, never): (&[usize], &[usize]),
        namespace: &str,
        uses: &mut Uses,
    ) {
        let (links, own_only) = self.links(command);
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        // A loop over an empty list binds no variable.
        let unbound = if never.is_empty() {
            Vec::new()
        } else {
            (self.registry).arg_indices_for_role(&command.texts[0], &args, ArgRole::LoopVarList)
        };
        let written = written.iter().filter(|index| !unbound.contains(index));
        for index in written.map(|index| index + 1) {
            if index >= command.texts.len() {
                continue;
            }
            let (word, literal) = self.name_word(command, index);
            // A bare name in a namespace creates no variable elsewhere.
            if !literal && is_dynamic_word(base(&word)) && namespace == "::" {
                if links && !own_only {
                    uses.link_computed(true);
                } else {
                    uses.unspelled = Unspelled::Written;
                }
            }
            let name = identities(&word, literal, namespace).0;
            if is_qualified(base(&word).as_bytes()) {
                uses.written.insert(name);
            } else if namespace == "::" && !links {
                uses.unqualified.insert(name);
            }
        }
    }

    /// What `command` uses by the script that its words from `first` on make
    /// between them, if there are several.
    fn split_script_uses(
        &self,
        command: &SegmentedCommand,
        first: usize,
        namespace: &Rc<str>,
        (at, depth): (u32, u32),
        uses: &mut Uses,
    ) {
        let words: Vec<_> = (first..command.texts.len())
            .map(|index| self.name_word(command, index))
            .collect();
        if words.len() < 2 {
            return;
        }
        uses.reach_unspelled(words.iter().any(|(_, literal)| !literal));
        let words: Vec<_> = words.iter().map(|(word, _)| word.as_ref()).collect();
        let script = words.join(" ");
        self.script_uses(&script, namespace, at, depth + 1, uses);
        if self.linked_tails(&script).is_empty() {
            let lambda = false;
            uses.unindexed.push(Unindexed {
                text: script,
                lambda,
            });
        }
    }

    /// Record what the expression `text` uses, but for the operands a constant
    /// keeps it from evaluating.
    fn expression_uses(
        &self,
        text: &str,
        namespace: &Rc<str>,
        at: u32,
        depth: u32,
        uses: &mut Uses,
    ) {
        let expr = crate::parse_expr_for_profile(text, self.registry.profile());
        let operands = Operands::of(&expr, Reached::Always, self.registry);
        let skips = |(_, reached): &(_, Reached)| *reached == Reached::Never;
        if operands.too_deep || !operands.found.iter().any(skips) {
            self.text_uses(text, namespace, at, depth, uses);
            return;
        }
        for (operand, _) in operands.found.iter().filter(|found| !skips(found)) {
            self.text_uses(&expr_text(operand), namespace, at, depth, uses);
        }
    }

    /// Record the variables the list `text` may name.
    fn list_uses(&self, text: &str, namespace: &str, at: u32, uses: &mut Uses) {
        let rules = WordValueRules::of_profile(self.registry.profile());
        for word in rules.split_list_tolerant(text) {
            if is_constraint_name(&word) {
                self.use_name(&word, namespace, at, uses);
            }
        }
    }

    /// Record the variables `command`, given `args`, names, but for the words `left_out` and
    /// those it only overwrites.
    fn named_uses(
        &self,
        spec: Option<&CommandSpec>,
        command: &SegmentedCommand,
        args: &[&str],
        left_out: &[usize],
        (namespace, at): (&str, u32),
        uses: &mut Uses,
    ) {
        let head = &command.texts[0];
        let overwrites = self.overwrites(spec, head, args);
        let naming = ArgRole::ALL
            .iter()
            .filter(|role| role.names_variable() && !(**role == ArgRole::VarWrite && overwrites));
        for role in naming {
            for index in self.registry.arg_indices_for_role(head, args, *role) {
                if index < args.len() && !left_out.contains(&index) {
                    let (word, literal) = self.name_word(command, index + 1);
                    self.use_variable((&word, literal), namespace, at, uses);
                }
            }
        }
    }

    /// Record the variable a command given a name links to: the
    /// `global` one, the namespace's `own_only`, or either.
    fn link_uses(
        (name, literal): (Cow<'_, str>, bool),
        namespace: &str,
        global: bool,
        own_only: bool,
        uses: &mut Uses,
    ) {
        let (own, fallback) = identities(&name, literal, namespace);
        if global {
            uses.add(fallback.unwrap_or(own), true);
            return;
        }
        if let Some(fallback) = fallback.filter(|_| !own_only) {
            uses.add(fallback, true);
        }
        uses.add(own, true);
    }

    /// The scripts of `head args` a constant condition keeps from running.
    fn never_run(&self, spec: Option<&CommandSpec>, head: &str, args: &[&str]) -> Vec<usize> {
        self.settled(spec, head, args).0
    }

    /// The scripts and conditions of `head args` a constant condition keeps
    /// from running, and those it selects. One that tests existence is not
    /// constant: what it finds is in question.
    fn settled(
        &self,
        spec: Option<&CommandSpec>,
        head: &str,
        args: &[&str],
    ) -> (Vec<usize>, Vec<usize>) {
        let policy = FoldPolicy::from_registry(self.registry);
        self.settled_by(spec, head, args, &|text| {
            let expr = crate::parse_expr_for_profile(text, self.registry.profile());
            constant_condition(&expr, policy)
        })
    }

    /// The same, where `truth` is what it can tell of a condition.
    fn settled_by(
        &self,
        spec: Option<&CommandSpec>,
        head: &str,
        args: &[&str],
        truth: &dyn Fn(&str) -> Option<bool>,
    ) -> (Vec<usize>, Vec<usize>) {
        let Some(plan) = spec
            .and_then(|_| self.registry.clause_plan(head, args))
            .filter(|plan| plan.defect.is_none())
        else {
            return (Vec::new(), Vec::new());
        };
        let (mut never, mut always) = (Vec::new(), Vec::new());
        // Whether every condition so far is false, once there is one.
        let mut refused = None;
        let (mut selected, mut looping) = (false, None);
        let mut lists = plan
            .clauses
            .iter()
            .filter(|clause| clause.operand(ArgRole::LoopVarList).is_some())
            .filter_map(|clause| args.get(clause.operand(ArgRole::Value)?))
            .peekable();
        let empty = lists.peek().is_some() && lists.all(|list| list.trim().is_empty());
        for clause in &plan.clauses {
            let condition = clause
                .operand(ArgRole::Expr)
                .and_then(|index| args.get(index))
                .and_then(|text| truth(text));
            let runs = match clause.timing {
                ClauseTiming::Selected => !selected && condition != Some(false),
                ClauseTiming::PerIteration | ClauseTiming::LoopFixture(LoopPhase::Next) => {
                    !empty && condition.or(looping) != Some(false)
                }
                _ => true,
            };
            if clause.timing == ClauseTiming::Selected {
                let test = clause.operand(ArgRole::Expr);
                let tested = test.is_some();
                never.extend(test.filter(|_| selected));
                always.extend(test.filter(|_| refused != Some(false)));
                let taken = if tested {
                    refused != Some(false) && condition == Some(true)
                } else {
                    refused == Some(true)
                };
                always.extend(clause.operand(ArgRole::Body).filter(|_| taken));
                refused = Some(refused != Some(false) && tested && condition == Some(false));
            }
            selected |= clause.timing == ClauseTiming::Selected && condition == Some(true);
            match clause.operand(ArgRole::Body) {
                Some(body) if !runs => never.push(body),
                None => looping = looping.or(condition),
                _ => {}
            }
        }
        (never, always)
    }

    /// The words of `head args` it evaluates though braces quote them, other
    /// than its scripts.
    fn evaluated(&self, spec: Option<&CommandSpec>, head: &str, args: &[&str]) -> Vec<usize> {
        if spec.is_none() {
            return Vec::new();
        }
        [ArgRole::Expr, ArgRole::CommandPrefix, ArgRole::OpaqueScript]
            .into_iter()
            .flat_map(|role| self.registry.arg_indices_for_role(head, args, role))
            .collect()
    }

    /// The words of `head args` that name what it writes.
    fn written(&self, head: &str, args: &[&str]) -> Vec<usize> {
        [ArgRole::VarWrite, ArgRole::LoopVarList]
            .into_iter()
            .flat_map(|role| self.registry.arg_indices_for_role(head, args, role))
            .collect()
    }

    /// The variables `command` destroys or may write, each with whether its
    /// name is literal.
    fn defined_variables(
        &self,
        role: Role,
        known: bool,
        command: &SegmentedCommand,
    ) -> Vec<(String, bool)> {
        let head = &command.texts[0];
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let spelled = |index: usize| {
            let (name, literal) = self.name_word(command, index + 1);
            (name.into_owned(), literal)
        };
        let named = |role| {
            let indices = self.registry.arg_indices_for_role(head, &args, role);
            indices.into_iter().map(spelled)
        };
        if role == Role::Destroyer {
            named(ArgRole::VarWrite).collect()
        } else if role == Role::Reducer {
            // With a pattern, it may leave any element.
            let last = args.len().checked_sub(1);
            let written = self.written(head, &args);
            let removed = last.filter(|last| written.contains(last));
            removed.map(spelled).into_iter().collect()
        } else if known {
            let rules = WordValueRules::of_profile(self.registry.profile());
            named(ArgRole::LoopVarList)
                .flat_map(|(names, literal)| {
                    let each = rules.split_word_names(&names).unwrap_or_default();
                    each.into_iter().map(move |name| (name, literal))
                })
                .chain(named(ArgRole::VarWrite))
                .collect()
        } else {
            // A command of the document's own may write any it is given.
            let words = args.iter().filter(|word| is_constraint_name(word));
            words.map(|word| ((*word).to_owned(), true)).collect()
        }
    }

    /// The namespace the scripts of `head args`, run in `namespace`, run in.
    fn inner_namespace(&self, namespace: &Rc<str>, head: &str, args: &[&str]) -> Rc<str> {
        let traits = self.registry.call_traits(head, args);
        if traits.contains(Traits::DEFINES_PROCEDURE)
            && let Some(name) = args.first()
        {
            return key_holder_and_tail(&qualify(namespace, name)).0.into();
        }
        self.registry
            .arg_indices_for_role(head, args, ArgRole::NamespaceName)
            .first()
            .filter(|_| {
                let body = ArgRole::Body;
                traits.contains(Traits::DECLARES_NAMESPACE)
                    || !self
                        .registry
                        .arg_indices_for_role(head, args, body)
                        .is_empty()
            })
            .and_then(|&index| args.get(index))
            .map_or_else(
                || Rc::clone(namespace),
                |name| qualify(namespace, name).into(),
            )
    }

    /// The namespace whose variables a script of `head args`, called in
    /// `namespace`, sees: the global one for `uplevel #0`.
    pub(super) fn namespace_run_in(&self, namespace: &str, head: &str, args: &[&str]) -> Rc<str> {
        if self.runs_globally(head, args) {
            return "::".into();
        }
        self.inner_namespace(&namespace.into(), head, args)
    }

    /// Whether `head args` runs its scripts in the global frame.
    fn runs_globally(&self, head: &str, args: &[&str]) -> bool {
        (self.registry.frame_effect(head))
            .is_some_and(|effect| effect.resolve_in(args, self.registry).0.is_global_frame())
    }

    /// The variables that the scripts of the command at `command`, run in the
    /// frame of `namespace`, may write by names that mean the same in every
    /// frame, as the global frame's own do, or `None` if its text doesn't show them.
    pub(super) fn written_by_command(
        &self,
        command: Span,
        namespace: &str,
    ) -> Option<FxHashSet<String>> {
        let mut uses = self.uses_of(command);
        if uses.unspelled == Unspelled::Written {
            return None;
        }
        if namespace == "::" {
            uses.written.extend(std::mem::take(&mut uses.unqualified));
        }
        self.written_with_calls(&uses)
    }

    fn uses_of(&self, command: Span) -> Uses {
        let mut uses = Uses::default();
        for found in self.commands(self.slice(command), 0) {
            let own = self.namespace_at(command.start());
            self.command_uses(&found, None, &own, command.start(), 0, &mut uses);
        }
        uses
    }

    /// Whether the scripts of the command at `command` show all their writes:
    /// none is through a link or in a procedure of the document.
    pub(super) fn shows_its_writes(&self, command: Span) -> bool {
        let uses = self.uses_of(command);
        let mut calls = uses.commands.iter();
        uses.linked.is_empty() && calls.all(|call| self.index().called(call).is_empty())
    }

    /// The variables that the document's procedure `head`, called at `at`, may
    /// write by names that mean the same in every frame.
    pub(super) fn written_by_call(&self, head: &str, at: u32) -> Option<FxHashSet<String>> {
        let mut uses = Uses::default();
        uses.commands
            .insert((self.namespace_at(at), head.to_owned()));
        self.written_with_calls(&uses)
    }

    /// Record `command`, in a script that the index leaves out, as one that
    /// defines `name`, and give what the new command may write. It replaces the
    /// command of an earlier test, and joins one of the same (`again`).
    pub(super) fn define_in_script(
        &self,
        (name, again): (&str, bool),
        command: Span,
    ) -> FxHashSet<String> {
        let own = self.namespace_at(command.start());
        let uses = self.span_uses(command, Skip::Defined, true, &own);
        let written = uses.written.iter().chain(&uses.linked).chain(&uses.names);
        let calls = uses.commands.iter().map(|(_, head)| head.as_str());
        self.record_in_script((name, again), written.cloned().collect(), calls)
    }

    /// As [`Self::define_in_script`], for an alias of `words`.
    pub(super) fn alias_in_script(
        &self,
        (name, again): (&str, bool),
        words: InvocationArguments<'_>,
    ) -> FxHashSet<String> {
        let words: Vec<_> = (0..words.len())
            .filter_map(|index| words.literal_at(index))
            .filter(|word| tcl_syntax::naming::is_bare_var_name(word))
            .collect();
        let written = words.iter().map(|&word| word.to_owned()).collect();
        self.record_in_script((name, again), written, words.into_iter())
    }

    fn record_in_script<'n>(
        &self,
        (name, again): (&str, bool),
        written: FxHashSet<String>,
        calls: impl Iterator<Item = &'n str>,
    ) -> FxHashSet<String> {
        let tail = |name: &str| key_holder_and_tail(name).1.to_owned();
        let mut defined = self.cache.defined_in_scripts.borrow_mut();
        let definition = defined.entry(tail(name)).or_default();
        if !again {
            *definition = ScriptDefinition::default();
        }
        definition.written.extend(written.iter().cloned());
        definition.calls.extend(calls.map(tail));
        written
    }

    /// What `head` may write, itself or through others that the scripts of
    /// tests define, where one of them defines it.
    pub(super) fn written_by_script_definition(&self, head: &str) -> Option<ScriptWrites> {
        let defined = self.cache.defined_in_scripts.borrow();
        let (first, _) = defined.get_key_value(key_holder_and_tail(head).1)?;
        let mut seen = FxHashSet::from_iter([first]);
        let mut pending = vec![first];
        let mut writes = ScriptWrites::default();
        while let Some(definition) = pending.pop().and_then(|name| defined.get(name)) {
            writes.add(&definition.written);
            if seen.len() > ScriptWrites::MOST {
                writes = ScriptWrites(None);
            }
            if writes.0.is_none() {
                break;
            }
            let calls = definition.calls.iter();
            pending.extend(calls.filter(|&name| defined.contains_key(name) && seen.insert(name)));
        }
        Some(writes)
    }

    /// The variables that the procedure `head`, called at `at`, is certain to
    /// leave unset: it unsets them, does not write them, and runs no command
    /// but builtins it spells.
    pub(super) fn unset_by_call(&self, head: &str, at: u32) -> Vec<String> {
        let index = self.index();
        let called = index.called_at(&(self.namespace_at(at), head.to_owned()), at);
        let [id] = called.as_slice() else {
            return Vec::new();
        };
        let definer = &index.definers[*id];
        let uses = self.span_uses(definer.command, Skip::Defined, true, &definer.namespace);
        if uses.unspelled != Unspelled::No
            || !uses.commands.is_empty()
            || !self.runs_to_its_last_unset(definer, at)
        {
            return Vec::new();
        }
        let inside = |other: usize| index.procedure_of(index.definers[other].scope) == Some(*id);
        let unset = |name: &&String| {
            let mut destroyers = index.by_variable.get(*name).into_iter().flatten();
            destroyers.any(|&other| {
                let destroyer = &index.definers[other];
                destroyer.role == Role::Destroyer && destroyer.is_sure_there() && inside(other)
            }) && !index
                .writers(name)
                .any(|other| !index.definers[other].links && inside(other))
        };
        uses.names.iter().filter(unset).cloned().collect()
    }

    /// Whether no command of the procedure's body before its last `unset` may
    /// leave it: none runs a script, and none is a `return`.
    fn runs_to_its_last_unset(&self, procedure: &Definer, at: u32) -> bool {
        let commands = self.commands(self.slice(procedure.command), 0);
        let body = commands.first().and_then(|command| command.texts.last());
        let commands = body.map_or_default(|body| self.commands(body, 0));
        let unsets = |command: &SegmentedCommand| {
            (command
                .texts
                .first()
                .and_then(|head| self.builtin(head, at)))
            .is_some_and(|spec| spec.traits.contains(Traits::DESTROYS_VARIABLE))
        };
        let plain = |command: &SegmentedCommand| {
            let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
            let head = command.texts.first().map_or("", String::as_str);
            (self
                .registry
                .arg_indices_for_role(head, &args, ArgRole::Body))
            .is_empty()
                && !command.texts.iter().any(|word| word.contains('['))
                && self.leaves(command, at, 0).is_none()
        };
        let last = commands.iter().rposition(unsets);
        last.is_some_and(|last| commands[..last].iter().all(plain))
    }

    /// What `uses` writes in another frame, and the document's procedures it
    /// calls do, or `None` where one computes such a name.
    fn written_with_calls(&self, uses: &Uses) -> Option<FxHashSet<String>> {
        let index = self.index();
        let mut written: FxHashSet<String> =
            uses.written.iter().chain(&uses.linked).cloned().collect();
        let mut seen: FxHashSet<Call> = FxHashSet::default();
        let mut calls: Vec<Call> = uses.commands.iter().cloned().collect();
        while let Some(call) = calls.pop() {
            for id in index.called(&call) {
                let definer = &index.definers[id];
                let uses = self.span_uses(definer.command, Skip::Defined, true, &definer.namespace);
                let own = |name: &&String| {
                    let mut writers = index.writers(name);
                    writers.any(|writer| {
                        let writer = &index.definers[writer];
                        !writer.links && index.procedure_of(writer.scope) == Some(id)
                    })
                };
                written.extend(uses.names.iter().filter(own).cloned());
                written.extend(uses.written.iter().chain(&uses.linked).cloned());
                let new = uses.commands.iter().cloned();
                calls.extend(new.filter(|call| seen.insert(call.clone())));
            }
        }
        let known = written.iter().all(|name| !is_dynamic_word(base(name)));
        known.then_some(written)
    }

    fn script_uses(&self, script: &str, namespace: &Rc<str>, at: u32, depth: u32, uses: &mut Uses) {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            return;
        }
        for command in self.commands(script, 0) {
            // One stopped by a bracket gives no value: only what ran matters.
            let brackets = self.brackets(&command, at);
            if let Some(last) = self.stopping(&brackets, at, depth) {
                for (script, _) in &brackets[..=last] {
                    self.script_uses(script, namespace, at, depth + 1, uses);
                }
                break;
            }
            self.command_uses(&command, None, namespace, at, depth, uses);
            if self.leaves(&command, at, depth).is_some() {
                break;
            }
        }
    }

    /// The bracketed scripts `command` may run before it does anything else, in
    /// order, each with whether it is certain to if those before it complete:
    /// those of its words, then of its first expression.
    fn brackets(&self, command: &SegmentedCommand, at: u32) -> Vec<(String, bool)> {
        let config = self.analyser.lexer_config();
        let scripts = |text: &str| command_subst_texts_with_config(text, config).into_iter();
        let mut brackets: Vec<_> = (0..command.texts.len())
            .filter(|&index| command.texts[index].contains('[') && !is_braced(command, index))
            .flat_map(|index| scripts(&command.texts[index]))
            .map(|script| (script, true))
            .collect();
        let Some(head) = command.texts.first() else {
            return brackets;
        };
        if !command.texts.iter().any(|text| text.contains('[')) || self.builtin(head, at).is_none()
        {
            return brackets;
        }
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let expressions = self
            .registry
            .arg_indices_for_role(head, &args, ArgRole::Expr);
        let first = expressions
            .first()
            .filter(|&&index| index < args.len())
            .map(|&index| self.name_word(command, index + 1))
            .filter(|(text, literal)| *literal && text.contains('['));
        if let Some((text, _)) = first {
            let expr = crate::parse_expr_for_profile(&text, self.registry.profile());
            let operands = Operands::of(&expr, Reached::Always, self.registry);
            for (operand, reached) in operands.found {
                let text = match operand {
                    _ if reached == Reached::Never => continue,
                    ExprNode::Command { text, .. } => text,
                    ExprNode::String { text, .. } => quoted_string_body(text).unwrap_or_default(),
                    _ => continue,
                };
                let certain = reached == Reached::Always && !operands.too_deep;
                brackets.extend(scripts(text).map(|script| (script, certain)));
            }
        }
        brackets
    }

    /// The first of `brackets` that is certain to run and never completes.
    fn stopping(&self, brackets: &[(String, bool)], at: u32, depth: u32) -> Option<usize> {
        brackets.iter().position(|(script, certain)| {
            *certain && self.script_leaves(script, at, depth + 1).is_some()
        })
    }

    /// How `command` completes if that is certain not to be normally: as a
    /// script does that it is certain to run and does not catch.
    fn leaves(
        &self,
        command: &SegmentedCommand,
        at: u32,
        depth: u32,
    ) -> Option<ExactInvocationCompletion> {
        let head = command.texts.first()?;
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            return None;
        }
        let brackets = self.brackets(command, at);
        if let Some(index) = self.stopping(&brackets, at, depth) {
            return self.script_leaves(&brackets[index].0, at, depth + 1);
        }
        let spec = self.builtin(head, at)?;
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        if self.is_template(Some(spec), command)
            && (1..command.texts.len()).all(|index| self.name_word(command, index).1)
        {
            let (text, _) = self.name_word(command, command.texts.len() - 1);
            let ended = self.template_end(&text, at, depth);
            // One before it might `break`.
            return ended.filter(|end| end.0 == 0).and_then(|end| end.1);
        }
        let traits = self.registry.call_traits(head, &args);
        if traits.contains(Traits::REPLACES_FRAME) {
            return Some(ExactInvocationCompletion::Tcl(CompletionCode::Return));
        }
        let bodies = self
            .registry
            .arg_indices_for_role(head, &args, ArgRole::Body);
        let words = segmented_command_arguments(command);
        let exact = self
            .registry
            .exact_invocation_completion_words(head, InvocationArguments::structured(&words), None)
            .filter(|leaves| *leaves != ExactInvocationCompletion::Tcl(CompletionCode::Ok));
        // Otherwise a command that runs scripts completes as they do.
        if exact.is_some() || bodies.is_empty() {
            return exact;
        }
        let runs = if traits.contains(Traits::DECLARES_NAMESPACE) {
            bodies.clone()
        } else {
            self.settled(Some(spec), head, &args).1
        };
        bodies
            .iter()
            .filter(|&index| runs.contains(index) && self.is_verbatim(command, index + 1))
            .find_map(|&index| self.script_leaves(args[index], at, depth + 1))
    }

    /// How `script` completes if that is certain not to be normally.
    pub(super) fn script_leaves(&self, script: &str, at: u32, depth: u32) -> Leaves {
        let known = |place| {
            let cache = self.cache.leaves.borrow();
            cache.get(&(depth, place))?.get(script).copied()
        };
        if let Some(leaves) = known(None) {
            return leaves;
        }
        let before = self.cache.placed.get();
        if let Some(leaves) = known(Some(at)) {
            self.cache.placed.set(true);
            return leaves;
        }
        self.cache.placed.set(false);
        let commands = self.commands(script, 0);
        let leaves = (commands.iter()).find_map(|command| self.leaves(command, at, depth));
        let placed = self.cache.placed.get();
        self.cache.placed.set(before || placed);
        let mut cache = self.cache.leaves.borrow_mut();
        let scripts = cache.entry((depth, placed.then_some(at))).or_default();
        scripts.insert(script.into(), leaves);
        leaves
    }

    /// Whether `command` substitutes the brackets in a braced word.
    fn is_template(&self, spec: Option<&CommandSpec>, command: &SegmentedCommand) -> bool {
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        spec.and_then(|_| {
            self.registry
                .substitutions_performed(&command.texts[0], &args)
        })
        .is_some_and(|kinds| kinds.commands)
            && command
                .texts
                .len()
                .checked_sub(1)
                .is_some_and(|last| self.name_word(command, last).1)
    }

    /// The bracket that ends the template `text`, and how the command given it
    /// then completes: not normally only after an error. A `break` ends it, and
    /// any other completion only gives the bracket its value.
    fn template_end(
        &self,
        text: &str,
        at: u32,
        depth: u32,
    ) -> Option<(usize, Option<ExactInvocationCompletion>)> {
        let scripts = command_subst_texts_with_config(text, self.analyser.lexer_config());
        let leaves = scripts
            .iter()
            .map(|script| self.script_leaves(script, at, depth + 1));
        leaves
            .enumerate()
            .find_map(|(index, leaves)| match leaves? {
                ExactInvocationCompletion::Tcl(CompletionCode::Break) => Some((index, None)),
                leaves @ (ExactInvocationCompletion::Tcl(CompletionCode::Error)
                | ExactInvocationCompletion::ProcessExit) => Some((index, Some(leaves))),
                ExactInvocationCompletion::Tcl(_) => None,
            })
    }

    /// What the anonymous procedure `text` uses.
    fn lambda_uses(&self, text: &str, at: u32, depth: u32, uses: &mut Uses) {
        let rules = WordValueRules::of_profile(self.registry.profile());
        let Ok(elements) = rules.split_list(text) else {
            return;
        };
        let [_, body, rest @ ..] = elements.as_slice() else {
            return;
        };
        // Its links end with its frame.
        let commands = self.commands(body, 0);
        if !body.contains('[') && commands.iter().all(|command| self.only_links(command)) {
            return;
        }
        let namespace = rest
            .first()
            .map_or_else(|| "::".to_owned(), |name| qualify("::", name));
        let mut found = Uses::default();
        self.script_uses(body, &Rc::from(namespace), at, depth, &mut found);
        if !found.shifts_frame {
            found.keep_global();
        }
        if found.shifts_frame {
            uses.unindexed.push(Unindexed {
                text: body.clone().into_owned(),
                lambda: true,
            });
        }
        // Where it runs a script in another frame, its text says what it writes.
        let written = if found.shifts_frame {
            &found.global
        } else {
            &found.names
        };
        uses.written.extend(written.iter().cloned());
        for name in &found.names {
            uses.add(name.clone(), true);
        }
        uses.written.extend(found.written);
        uses.linked.extend(found.linked);
        uses.unindexed.extend(found.unindexed);
        uses.unspelled = uses.unspelled.max(found.unspelled);
        uses.commands.extend(found.commands);
        uses.passed.extend(found.passed);
    }

    /// What a command that makes the substitutions `kinds` in `text` uses.
    fn template_uses(
        &self,
        text: &str,
        kinds: SubstitutionKinds,
        (namespace, at): (&Rc<str>, u32),
        depth: u32,
        uses: &mut Uses,
    ) {
        let config = self.analyser.lexer_config();
        let mut scripts = command_subst_texts_with_config(text, config);
        let end = self
            .template_end(text, at, depth)
            .filter(|_| kinds.commands);
        let text = if let Some((end, _)) = end {
            scripts.truncate(end + 1);
            let mut length = 0;
            for script in &scripts {
                let bracket = format!("[{script}]");
                length += text[length..]
                    .find(&bracket)
                    .map_or(0, |at| at + bracket.len());
            }
            &text[..length]
        } else {
            text
        };
        if kinds.variables {
            // Without command substitution, a bracket is only text.
            let text = if kinds.commands {
                Cow::Borrowed(text)
            } else {
                Cow::Owned(text.replace(['[', ']'], " "))
            };
            for (form, literal) in self.references(&text) {
                self.use_variable((&form, literal), namespace, at, uses);
            }
        }
        if kinds.commands {
            for script in scripts {
                self.script_uses(&script, namespace, at, depth + 1, uses);
            }
        }
    }

    /// What `text`, a word or an expression, uses by substituting.
    fn text_uses(&self, text: &str, namespace: &Rc<str>, at: u32, depth: u32, uses: &mut Uses) {
        let config = self.analyser.lexer_config();
        for (form, literal) in self.references(text) {
            self.use_variable((&form, literal), namespace, at, uses);
            // The key's own substitutions choose the element.
            let key = form.split_once('(').filter(|_| !literal);
            if let Some((_, key)) = key.filter(|_| !MAX_BRACKET_TEXT_DEPTH.exceeded(depth)) {
                self.text_uses(key, namespace, at, depth + 1, uses);
            }
        }
        for script in command_subst_texts_with_config(text, config) {
            self.script_uses(&script, namespace, at, depth + 1, uses);
        }
    }

    fn builtin(&self, head: &str, at: u32) -> Option<&'a CommandSpec> {
        let identities = &self.analyser.head_identities;
        if identities.depends_on_place(head) {
            self.cache.placed.set(true);
        }
        let command = identities.called_command_at(self.registry, head, at)?;
        self.registry.get(command)
    }

    fn index(&self) -> &Index {
        self.cache.index.get_or_init(|| {
            let mut index = Index::default();
            let end = u32::try_from(self.analyser.source.len()).unwrap_or(0);
            self.index_script(Span::new(0, end), None, &Rc::from("::"), 0, &mut index);
            index
        })
    }

    fn role(&self, spec: Option<&CommandSpec>, head: &str, args: &[Span], texts: &[&str]) -> Role {
        let has = |bit| spec.is_some_and(|spec| spec.traits.contains(bit));
        let constraint = spec
            .and_then(|spec| spec.defines_symbol)
            .filter(|symbol| symbol.kind == DefinedSymbolKind::Constraint);
        if let Some(symbol) = constraint {
            let value = symbol.requires_arg.map(usize::from);
            Role::Constraint(value.and_then(|value| args.get(value)).copied())
        } else if has(Traits::DEFINES_PROCEDURE) {
            Role::Procedure
        } else if has(Traits::DESTROYS_VARIABLE) {
            Role::Destroyer
        } else if self
            .registry
            .call_traits(head, texts)
            .contains(super::ordered_scripts::ARRAY_REDUCTION)
        {
            Role::Reducer
        } else {
            Role::Other
        }
    }

    /// Whether `head args` is certain to write what it names, and reads none of
    /// what that held.
    fn overwrites(&self, spec: Option<&CommandSpec>, head: &str, args: &[&str]) -> bool {
        let Some(spec) = spec else {
            return false;
        };
        let traits = self.registry.call_traits(head, args);
        !traits.contains(Traits::READS_BEFORE_WRITE)
            && args.len() > 1
            && (traits.contains(Traits::UNCONDITIONAL_VARIABLE_WRITE)
                || (spec.assigns_variable_at.is_some() && spec.subcommands.is_empty()))
    }

    fn loops(&self, head: &str, args: &[&str]) -> bool {
        let names = self
            .registry
            .arg_indices_for_role(head, args, ArgRole::LoopVarList);
        !names.is_empty()
    }

    /// Record the variables `head args`, at `at`, makes `namespace`'s own.
    fn declare(&self, head: &str, args: &[String], namespace: &str, at: u32, out: &mut Index) {
        let globals = global_scope_alias_local_indices(self.registry, head, args);
        let own = scope_alias_local_indices(self.registry, head, args)
            .into_iter()
            .filter(|index| !globals.contains(index))
            .map(|index| qualify(namespace, &args[index]));
        for name in own {
            out.declared.entry(name).or_insert(at);
        }
    }

    /// The definer `command` of `namespace` is, whose scripts run in `inner`,
    /// where its place is still to be given.
    fn definer(
        &self,
        spec: Option<&CommandSpec>,
        command: &SegmentedCommand,
        role: Role,
        (namespace, inner): (&Rc<str>, &Rc<str>),
    ) -> Definer {
        let spelled = command.texts[0].as_str();
        let texts: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let runs_in = if role == Role::Procedure {
            inner
        } else {
            namespace
        };
        Definer {
            command: command.span,
            scope: None,
            role,
            namespace: Rc::clone(runs_in),
            outer: 0,
            sure: Sure::No,
            overwrites: self.overwrites(spec, spelled, &texts)
                && global_scope_alias_local_indices(self.registry, spelled, command.args())
                    .is_empty(),
            loops: spec.is_some() && self.loops(spelled, &texts),
            links: spec.is_some() && self.only_links(command),
            caller: spec
                .is_none()
                .then(|| (Rc::clone(namespace), spelled.to_owned())),
            order: 0,
        }
    }

    fn index_script(
        &self,
        script: Span,
        scope: Option<usize>,
        namespace: &Rc<str>,
        depth: u32,
        out: &mut Index,
    ) {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            return;
        }
        let Some(text) = self.analyser.source.get(script.as_range()) else {
            return;
        };
        let commands = self.commands(text, script.start());
        for (place, command) in commands.into_iter().enumerate() {
            let end = command.span.end().min(script.end());
            let words = word_spans(&command, end);
            let [head, args @ ..] = words.as_slice() else {
                continue;
            };
            let spelled = command.texts[0].as_str();
            let spec = self.builtin(spelled, head.start());
            let texts: Vec<&str> = command.args().iter().map(String::as_str).collect();
            let command_span = Span::new(head.start(), end);
            let role = self.role(spec, spelled, args, &texts);
            let inner_namespace = self.inner_namespace(namespace, spelled, &texts);
            let sure = out.sure(scope, place, &texts);
            let certain = sure == Sure::Always;
            if spec.is_some() && certain {
                self.declare(spelled, command.args(), namespace, head.start(), out);
            }
            let outer = out.outer(scope, certain, head.start());
            let mut definer = self.definer(spec, &command, role, (namespace, &inner_namespace));
            (definer.command, definer.scope) = (command_span, scope);
            (definer.outer, definer.sure) = (outer, sure);
            let id = out.definers.len();
            let (scripts, stopped) = self.parts(spec, &command, &words, depth);
            if !stopped {
                self.define(spec, &command, definer, out);
            }
            let own = id..out.definers.len();
            if !stopped {
                self.note(
                    spec,
                    &command,
                    (command_span, scope, certain),
                    namespace,
                    out,
                );
            }
            let count = scripts.len();
            // How many of the scripts run before the command itself.
            let before = scripts
                .iter()
                .take_while(|&&(word, _, runs)| runs.is_some() && !self.name_word(&command, word).1)
                .count();
            let shifts_frame =
                spec.is_some_and(|spec| spec.traits.contains(Traits::EVALUATES_IN_SHIFTED_FRAME));
            for (nth, (word, script, substituted)) in scripts.into_iter().enumerate() {
                if nth == before {
                    out.order(own.clone());
                }
                let evaluated = substituted.is_none();
                let inner = out.scopes.len();
                let procedure = evaluated && role == Role::Procedure;
                let runs = if let Some(runs) = substituted {
                    runs
                } else {
                    self.script_certainty(spec, spelled, &texts, word - 1)
                };
                out.scopes.push(Scope {
                    command: command_span,
                    word: (runs != Certain::Chosen).then_some(word),
                    procedure: procedure.then_some(id).or_else(|| out.procedure_of(scope)),
                    parent: scope,
                    local: procedure || (out.is_local(scope) && !(evaluated && shifts_frame)),
                    deferred: procedure || out.is_deferred(scope),
                    shifted: evaluated
                        && inner_namespace == *namespace
                        && (shifts_frame || scope.is_some_and(|scope| out.scopes[scope].shifted)),
                    certain: runs.given(certain),
                    certain_there: if procedure {
                        Certain::All
                    } else {
                        runs.given(sure != Sure::No)
                    },
                    catcher: out.catcher_of(inner, scope, runs).filter(|_| !procedure),
                    namespace: Rc::clone(namespace),
                    outer,
                });
                let within = if evaluated {
                    &inner_namespace
                } else {
                    namespace
                };
                self.index_script(script, Some(inner), within, depth + 1, out);
            }
            if before == count {
                out.order(own);
            }
            if !stopped && scope.is_none() {
                self.index_ordered_scripts(spec, &command, &words, out);
            }
            if stopped || self.leaves(&command, head.start(), depth).is_some() {
                break;
            }
        }
    }

    /// Index `command`, at `span`, if it is certain to call a procedure of the
    /// document without arguments, or runs a script in another frame.
    fn note(
        &self,
        spec: Option<&CommandSpec>,
        command: &SegmentedCommand,
        (span, scope, certain): (Span, Option<usize>, bool),
        namespace: &Rc<str>,
        out: &mut Index,
    ) {
        let head = &command.texts[0];
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        if spec.is_none() {
            if certain && args.is_empty() {
                let call = (Rc::clone(namespace), head.clone());
                out.calls.push((call, span.end()));
            }
            return;
        }
        let mut linked = self.names_linked(command);
        if self.runs_elsewhere(head, &args) {
            if !out.is_deferred(scope) {
                out.elsewhere.push(span);
                let catcher = out.catcher(scope);
                out.caught.extend(catcher.map(|catcher| (span, catcher)));
            }
            let bodies = self
                .registry
                .arg_indices_for_role(head, &args, ArgRole::Body);
            if let Some(words) = bodies.first().and_then(|&first| args.get(first..))
                && words.len() > 1
            {
                linked = self.linked_tails(&words.join(" "));
            }
        }
        if !linked.is_empty() {
            out.links.push((span, linked));
        }
    }

    /// Index the constraints the ordered scripts of the document's `command`
    /// register. What else they do is the replay's.
    fn index_ordered_scripts(
        &self,
        spec: Option<&CommandSpec>,
        command: &SegmentedCommand,
        words: &[Span],
        out: &mut Index,
    ) {
        let whole = spec.and_then(|spec| {
            let config = self.analyser.lexer_config();
            crate::packed_options::unpacked(&self.analyser.source, spec, command, config)
        });
        let spans;
        let (command, words) = match &whole {
            Some(whole) => {
                let packed = command.argv.last().and_then(|word| {
                    tcl_lexer::word_closer_offset_at(&self.analyser.source, word.span)
                });
                spans = word_spans(whole, packed.unwrap_or(command.span.end()));
                (whole, spans.as_slice())
            }
            None => (command, words),
        };
        let arguments = segmented_command_arguments(command);
        let Some(phases) = spec
            .and_then(|spec| spec.test_call)
            .and_then(|test| test.scripts(InvocationArguments::structured(&arguments)))
        else {
            return;
        };
        let namespace: Rc<str> = Rc::from("::");
        let mut set_up = phases.guard.is_none();
        for phase in [phases.setup, phases.body, phases.cleanup] {
            let Some(index) = phase.map(|index| index + 1) else {
                continue;
            };
            let (true, Some(&word)) = (is_braced(command, index), words.get(index)) else {
                set_up = false;
                continue;
            };
            // A failed setup skips the body, and nothing skips the cleanup.
            let mut runs = set_up || (phase == phases.cleanup && phases.guard.is_none());
            for inner in self.commands(unbraced(self.slice(word)), word.start() + 1) {
                let spans = word_spans(&inner, inner.span.end().min(word.end()));
                let [head, args @ ..] = spans.as_slice() else {
                    continue;
                };
                let spelled = inner.texts[0].as_str();
                let spec = self.builtin(spelled, head.start());
                let texts: Vec<&str> = inner.args().iter().map(String::as_str).collect();
                let role = self.role(spec, spelled, args, &texts);
                if matches!(role, Role::Constraint(_)) {
                    let mut definer =
                        self.definer(spec, &inner, Role::Other, (&namespace, &namespace));
                    definer.command = Span::new(head.start(), inner.span.end().min(word.end()));
                    definer.role = role;
                    definer.outer = command.span.start();
                    definer.sure = if runs { Sure::Always } else { Sure::No };
                    let id = out.definers.len();
                    self.define(spec, &inner, definer, out);
                    out.order(id..out.definers.len());
                }
                if self.leaves(&inner, head.start(), 0).is_some() {
                    runs = false;
                }
            }
            if phase == phases.setup {
                set_up = runs;
            }
        }
    }

    /// How much of the script `index` of `head args`, certain to run, is.
    fn script_certainty(
        &self,
        spec: Option<&CommandSpec>,
        head: &str,
        args: &[&str],
        index: usize,
    ) -> Certain {
        let traits = self.registry.call_traits(head, args);
        let declares = spec.is_some() && traits.contains(Traits::DECLARES_NAMESPACE);
        let shifts = spec.is_some() && traits.contains(Traits::EVALUATES_IN_SHIFTED_FRAME);
        if declares || shifts || self.settled(spec, head, args).1.contains(&index) {
            Certain::All
        } else if self.protected(spec, head, args).contains(&index) {
            Certain::First
        } else {
            Certain::Nothing
        }
    }

    /// Index `definer`, `command`, under what it defines.
    fn define(
        &self,
        spec: Option<&CommandSpec>,
        command: &SegmentedCommand,
        definer: Definer,
        out: &mut Index,
    ) {
        if matches!(definer.role, Role::Procedure | Role::Constraint(_)) {
            if command.texts.len() > 1 {
                let (word, literal) = self.name_word(command, 1);
                out.define((&word, literal), definer);
            }
            return;
        }
        for (word, literal) in self.defined_variables(definer.role, spec.is_some(), command) {
            out.define_variable((&word, literal), definer.clone());
        }
    }

    /// The scripts of `head args` that run whatever becomes of them.
    fn protected(&self, spec: Option<&CommandSpec>, head: &str, args: &[&str]) -> Vec<usize> {
        let plan = spec.and_then(|_| self.registry.clause_plan(head, args));
        let clauses = plan.map_or_default(|plan| plan.clauses);
        let protected = clauses
            .iter()
            .filter(|clause| clause.timing == ClauseTiming::Protected);
        protected
            .filter_map(|clause| clause.operand(ArgRole::Body))
            .collect()
    }

    /// The scripts of `command`, each with the word it is in and, if it is in
    /// brackets, how much of it is certain to run where `command` is, and
    /// whether one never completes. Neither the command nor a later bracket
    /// runs then.
    fn parts(
        &self,
        spec: Option<&CommandSpec>,
        command: &SegmentedCommand,
        words: &[Span],
        depth: u32,
    ) -> (Vec<(usize, Span, Option<Certain>)>, bool) {
        let at = words[0].start();
        let mut substituted = self.substitutions(spec, command, words);
        // A command substitutes its unbraced words before it does anything.
        let literal = |word: usize| self.name_word(command, word).1;
        substituted.sort_by_key(|part| literal(part.0));
        let template = self.is_template(spec, command);
        if template {
            let last = words.len() - 1;
            let end = self.template_end(&self.name_word(command, last).0, at, depth);
            let before = substituted.iter().filter(|part| part.0 < last).count();
            if let Some((end, _)) = end {
                substituted.truncate(before + end + 1);
            }
        }
        let stop = substituted.iter().position(|&(word, script, runs)| {
            runs == Certain::Eager
                && !(template && literal(word))
                && self.script_leaves(self.slice(script), at, depth).is_some()
        });
        let mut parts = Vec::new();
        if let Some(stop) = stop {
            substituted.truncate(stop + 1);
        } else {
            let scripts = self.scripts(spec, command, words).into_iter();
            parts.extend(scripts.map(|(word, script)| (word, script, None)));
        }
        let substituted = substituted.into_iter();
        parts.extend(substituted.map(|(word, script, runs)| (word, script, Some(runs))));
        parts.sort_by_key(|part| {
            let own = part.2.is_none() || literal(part.0);
            (own, if own { part.0 } else { 0 })
        });
        (parts, stop.is_some())
    }

    /// The bracketed scripts `command` substitutes, each with the word it is in
    /// and how much of it is certain to run where `command` is.
    fn substitutions(
        &self,
        spec: Option<&CommandSpec>,
        command: &SegmentedCommand,
        words: &[Span],
    ) -> Vec<(usize, Span, Certain)> {
        let head = &command.texts[0];
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let expressions = spec.map_or_default(|_| {
            self.registry
                .arg_indices_for_role(head, &args, ArgRole::Expr)
        });
        let template = spec
            .and_then(|_| self.registry.substitutions_performed(head, &args))
            .is_some_and(|kinds| kinds.commands);
        let config = self.analyser.lexer_config();
        let (never, always) = self.settled(spec, head, &args);
        let mut scripts = Vec::new();
        for (index, &word) in words.iter().enumerate().skip(1) {
            let spelled = self.slice(word);
            let expression = expressions.contains(&(index - 1));
            let (constant, literal) = self.name_word(command, index);
            // One in quotes is read as in braces if it substitutes nothing.
            let braced = spelled.starts_with('{') || (literal && (expression || template));
            if !spelled.contains('[')
                || (braced && !expression && !template)
                || (braced && never.contains(&(index - 1)))
            {
                continue;
            }
            let text = if spelled.starts_with('{') || !braced {
                unbraced(spelled)
            } else {
                &constant
            };
            let texts = command_subst_texts_with_config(text, config);
            let mut reached = Vec::new();
            // One may end a template early, and a computed option may keep it
            // from running any.
            let certain = if !braced {
                texts.len()
            } else if expression {
                let first = expressions.first() == Some(&(index - 1));
                let runs = if first || always.contains(&(index - 1)) {
                    Reached::Always
                } else {
                    Reached::Maybe
                };
                let expr = crate::parse_expr_for_profile(text, self.registry.profile());
                for (operand, runs) in Operands::of(&expr, runs, self.registry).found {
                    let text = match operand {
                        ExprNode::Command { text, .. } => Some(text.as_str()),
                        ExprNode::String { text, .. } => quoted_string_body(text),
                        _ => None,
                    };
                    let texts =
                        text.map_or_default(|text| command_subst_texts_with_config(text, config));
                    reached.extend(texts.into_iter().map(|text| (text, runs)));
                }
                0
            } else {
                usize::from((1..index).all(|index| self.name_word(command, index).1))
            };
            let mut reached = reached.into_iter().peekable();
            let mut from = 0;
            for (nth, script) in texts.into_iter().enumerate() {
                let runs = match reached.next_if(|(text, _)| *text == script) {
                    Some((_, Reached::Never)) => None,
                    Some((_, Reached::Always)) => Some(Certain::Eager),
                    _ if nth < certain => Some(Certain::Eager),
                    _ if braced && expression => Some(Certain::Chosen),
                    _ => Some(Certain::Nothing),
                };
                let rest = &spelled[from..];
                let plain = |close| {
                    let at = rest.find(&format!("[{script}{close}"))?;
                    Some(at..at + 1 + script.len())
                };
                let Some(found) = plain("]")
                    .or_else(|| plain("\\]"))
                    .or_else(|| self.escaped(rest, &script))
                else {
                    continue;
                };
                let start = from + found.start + 1;
                from += found.end;
                if let (Some(runs), Ok(start), Ok(end)) =
                    (runs, u32::try_from(start), u32::try_from(from))
                {
                    let span = Span::new(word.start() + start, word.start() + end);
                    scripts.push((index, span, runs));
                }
            }
        }
        scripts
    }

    /// Where `text`, a quoted word, has the bracket whose `script` it spells
    /// with escapes, less its closing one. Only words a script would read the
    /// same with its escapes as without.
    fn escaped(&self, text: &str, script: &str) -> Option<std::ops::Range<usize>> {
        if script.contains(['[', '$', '{', '\\', ';', '\n']) {
            return None;
        }
        let config = self.analyser.lexer_config();
        let ends = || text.match_indices("\\]").map(|(at, _)| at);
        text.match_indices('[').find_map(|(start, _)| {
            let end = ends().find(|&end| {
                text.get(start + 1..end)
                    .and_then(|text| config.read_escapes(text))
                    .is_some_and(|text| text == script)
            })?;
            let words = |script: &str| {
                let commands = self.commands(script, 0);
                commands.first().map(|command| command.texts.len())
            };
            (words(&text[start + 1..end]) == words(script)).then_some(start..end)
        })
    }

    /// The braced scripts of `command`, each with the word it is in: any
    /// braced word, for a command of the document's own.
    fn scripts(
        &self,
        spec: Option<&CommandSpec>,
        command: &SegmentedCommand,
        words: &[Span],
    ) -> Vec<(usize, Span)> {
        // The replay owns a test's scripts: only its words run here.
        if spec.is_some_and(|spec| spec.test_call.is_some()) {
            return Vec::new();
        }
        let head = &command.texts[0];
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let list = spec.and_then(|_| self.case_list(head, &args));
        let bodies = self
            .registry
            .arg_indices_for_role(head, &args, ArgRole::Body);
        let never = self.never_run(spec, head, &args);
        let mut scripts = Vec::new();
        for (index, &word) in words.iter().enumerate().skip(1) {
            let spelled = self.slice(word);
            if never.contains(&(index - 1))
                || (spec.is_some() && !bodies.contains(&(index - 1)))
                || !(is_braced(command, index)
                    || spec.is_some() && self.is_verbatim(command, index))
            {
                continue;
            }
            if let Some((_, case)) = list.filter(|&(list, _)| list == index - 1) {
                let clauses = flatten_case_list_clauses(
                    &self.analyser.source,
                    &command.texts[index],
                    command.argv[index],
                    &case,
                    self.analyser.lexer_config(),
                );
                scripts.extend(clauses.iter().filter_map(|(_, (text, token))| {
                    let start = token.span.start() + u32::from(token.content_offset);
                    let script = Span::new(start, start + u32::try_from(text.len()).ok()?);
                    let verbatim = self.analyser.source.get(script.as_range()) == Some(text);
                    verbatim.then_some((index, script))
                }));
                continue;
            }
            let text = command.texts[index].as_str();
            let at = spelled.find(text).map(u32::try_from);
            if let (Some(Ok(at)), Ok(length)) = (at, u32::try_from(text.len())) {
                let start = word.start() + at;
                scripts.push((index, Span::new(start, start + length)));
            }
        }
        scripts
    }

    /// The argument of `head args` that lists patterns and their scripts.
    fn case_list(&self, head: &str, args: &[&str]) -> Option<(usize, CaseListSpec)> {
        let (case, invocation) = self.registry.case_invocation(head, args, None)?;
        Some((invocation.clause_list_index?, case))
    }

    /// What the script `text`, or the scripts it lists for `case`, uses.
    fn body_uses(
        &self,
        text: &str,
        case: Option<&CaseListSpec>,
        (namespace, globally): (&Rc<str>, bool),
        (at, depth): (u32, u32),
        uses: &mut Uses,
    ) {
        let own = globally.then(|| std::mem::take(&mut uses.unqualified));
        if let Some(case) = case {
            for script in self.clause_scripts(text, case) {
                self.script_uses(&script, namespace, at, depth, uses);
            }
        } else {
            self.script_uses(text, namespace, at, depth, uses);
        }
        if let Some(own) = own {
            // Its unqualified names are the global frame's.
            let global = std::mem::replace(&mut uses.unqualified, own);
            uses.written.extend(global);
        }
    }

    /// The scripts that `text` lists for `case`.
    fn clause_scripts(&self, text: &str, case: &CaseListSpec) -> Vec<String> {
        let end = u32::try_from(text.len()).unwrap_or(0);
        let token = Token::with_content_offset(TokenType::Str, Span::new(0, end), 0);
        let config = self.analyser.lexer_config();
        flatten_case_list_clauses(text, text, token, case, config)
            .into_iter()
            .map(|(_, (script, _))| script.clone())
            .collect()
    }
}

impl Index {
    /// The last of `ids`, all of one procedure, that is certain to run in it
    /// before `at` and leaves nothing of what those before it wrote.
    fn last_there(&self, ids: impl Iterator<Item = usize>, at: u32) -> Option<usize> {
        ids.filter(|&id| {
            let definer = &self.definers[id];
            definer.is_sure_there() && definer.overwrites && definer.command.end() <= at
        })
        .max_by_key(|&id| self.definers[id].order)
    }

    /// Whether what `id` wrote may be there at `at` of its procedure, given the
    /// `last` to replace it: it runs since, or a command around both repeats.
    fn reaches_there(&self, id: usize, last: Option<usize>, at: u32) -> bool {
        let definer = &self.definers[id];
        let since = last.is_none_or(|last| self.definers[last].order <= definer.order);
        (definer.start() < at && since)
            || std::iter::successors(definer.scope, |&scope| self.scopes[scope].parent)
                .map(|scope| &self.scopes[scope])
                .take_while(|scope| self.is_local(scope.parent))
                .any(|scope| scope.command.as_range().contains(&(at as usize)))
    }

    /// Record that the definers `ids` run now.
    fn order(&mut self, ids: std::ops::Range<usize>) {
        self.ran += 1;
        for id in ids {
            self.definers[id].order = self.ran;
        }
    }

    /// Index `definer` under the name `word`, which may be `literal`.
    fn define(&mut self, (word, literal): (&str, bool), definer: Definer) {
        let id = self.definers.len();
        if definer.role == Role::Procedure {
            let holder = &definer.namespace;
            let name = qualify("::", word);
            let tail = key_holder_and_tail(&name).1;
            let tails = self.procedure_tails.entry(tail.to_owned()).or_default();
            tails.push(id);
            let name = qualify(holder, tail);
            self.procedures.entry(name).or_default().push(id);
        } else if !literal {
            self.dynamic.push((word.to_owned(), id));
        } else {
            let constraints = self.constraints.entry(word.to_owned()).or_default();
            constraints.push(id);
        }
        self.definers.push(definer);
    }

    fn define_variable(&mut self, (word, literal): (&str, bool), mut definer: Definer) {
        let id = self.definers.len();
        let (own, fallback) = identities(word, literal, &definer.namespace);
        if !literal && is_dynamic_word(base(word)) {
            return;
        }
        let qualified = is_qualified(word.as_bytes());
        if qualified {
            self.qualified.insert(id);
        }
        if definer.is_sure() && definer.overwrites && qualified {
            let declared = self.declared.entry(base(&own).to_owned());
            declared.or_insert(definer.start());
        }
        let fallback = fallback.filter(|_| !self.declares(base(&own), definer.start() + 1));
        // It writes one of the two, not both, unless that is a procedure's own.
        definer.overwrites &= fallback.is_none() || self.is_local(definer.scope);
        for name in std::iter::once(own).chain(fallback) {
            let array = base(&name);
            if array != name {
                let elements = self.by_element.entry(array.to_owned()).or_default();
                elements.push(id);
            }
            self.by_variable.entry(name).or_default().push(id);
        }
        self.definers.push(definer);
    }

    /// Whether definer `id` may create a global. A bare name in a
    /// namespace's script reaches a global only where there is one.
    fn may_create(&self, id: usize) -> bool {
        let definer = &self.definers[id];
        self.qualified.contains(&id)
            || *definer.namespace == *"::"
            || self.is_local(definer.scope)
            || definer
                .scope
                .is_some_and(|scope| self.scopes[scope].shifted)
    }

    /// Whether a namespace has the variable `name` as its own at `at`.
    fn declares(&self, name: &str, at: u32) -> bool {
        self.declared.get(name).is_some_and(|&declared| {
            declared < at
                && !self.by_variable.get(name).into_iter().flatten().any(|&id| {
                    let definer = &self.definers[id];
                    definer.role == Role::Destroyer && (declared..at).contains(&definer.start())
                })
        })
    }

    /// The definer of the procedure `scope` is in.
    fn procedure_of(&self, scope: Option<usize>) -> Option<usize> {
        scope.and_then(|scope| self.scopes[scope].procedure)
    }

    /// Whether `scope` is in the frame of a procedure's body.
    fn is_local(&self, scope: Option<usize>) -> bool {
        scope.is_some_and(|scope| self.scopes[scope].local)
    }

    /// Where the command that decides whether one at `start` of `scope` runs,
    /// and what runs with it, starts: `start` itself, if it is `certain` and
    /// so is all around it.
    fn outer(&self, scope: Option<usize>, certain: bool, start: u32) -> u32 {
        scope
            .map(|scope| &self.scopes[scope])
            .filter(|scope| {
                !certain || scope.certain != Certain::All || scope.outer != scope.command.start()
            })
            .map_or(start, |scope| scope.outer)
    }

    /// Whether the command `texts`, at `place` in `scope`, is certain to run.
    fn sure(&self, scope: Option<usize>, place: usize, texts: &[&str]) -> Sure {
        let Some(scope) = scope.map(|scope| &self.scopes[scope]) else {
            return Sure::Always;
        };
        let runs = |certain| match certain {
            Certain::All | Certain::Eager => true,
            Certain::First => place == 0 && !texts.iter().any(|text| is_dynamic_word(text)),
            Certain::Chosen | Certain::Nothing => false,
        };
        if runs(scope.certain) {
            Sure::Always
        } else if runs(scope.certain_there) {
            Sure::There
        } else {
            Sure::No
        }
    }

    /// Whether a procedure runs `scope`.
    fn is_deferred(&self, scope: Option<usize>) -> bool {
        scope.is_some_and(|scope| self.scopes[scope].deferred)
    }

    fn catcher(&self, scope: Option<usize>) -> Option<usize> {
        self.scopes[scope?].catcher
    }

    /// What stops the errors of the new scope `id`, which stands in `parent`.
    fn catcher_of(&self, id: usize, parent: Option<usize>, runs: Certain) -> Option<usize> {
        self.catcher(parent)
            .or_else(|| (runs == Certain::First).then_some(id))
    }

    /// Where the document runs `definer`: at any time, for a procedure's.
    fn runs_at(&self, id: usize) -> u32 {
        let definer = &self.definers[id];
        if self.is_deferred(definer.scope) {
            u32::MAX
        } else {
            definer.outer
        }
    }

    /// The procedures `call` may run: the one it names, or where the document
    /// has none so named, any it may import.
    fn called(&self, (namespace, head): &Call) -> Vec<usize> {
        bareword_resolution_candidates(namespace, head)
            .iter()
            .find_map(|name| self.procedures.get(name))
            .or_else(|| {
                (!is_qualified(head.as_bytes()))
                    .then(|| self.procedure_tails.get(head))
                    .flatten()
            })
            .cloned()
            .unwrap_or_default()
    }

    /// Those of [`Self::called`] that may be in force at `at`: defined by
    /// then, and not replaced by a certain definition since.
    fn called_at(&self, call: &Call, at: u32) -> Vec<usize> {
        let called = self.called(call);
        if at == u32::MAX {
            return called;
        }
        let replaced = called
            .iter()
            .map(|&id| &self.definers[id])
            .filter(|definer| definer.is_sure() && definer.outer < at)
            .map(Definer::start)
            .max();
        let in_force = |id: &usize| {
            let definer = &self.definers[*id];
            self.is_deferred(definer.scope)
                || (definer.outer <= at
                    && replaced.is_none_or(|replaced| replaced <= definer.start()))
        };
        called.into_iter().filter(in_force).collect()
    }

    /// Whether `call` runs a procedure that registers a computed name.
    fn registers(&self, call: &Call) -> bool {
        self.called(call).into_iter().any(|id| {
            let body = self.definers[id].command.as_range();
            let mut computed = self.dynamic.iter();
            computed.any(|&(_, id)| body.contains(&(self.definers[id].start() as usize)))
        })
    }

    /// The definers whose value `name` may hold.
    fn writers(&self, name: &str) -> impl Iterator<Item = usize> {
        containers(name)
            .filter_map(|name| self.by_variable.get(name))
            .chain(self.by_element.get(name))
            .flatten()
            .copied()
            .filter(|&id| self.definers[id].role == Role::Other)
    }
}

impl Scope {
    /// Whether nothing its command uses decides if all of it runs.
    fn always_runs(&self) -> bool {
        matches!(self.certain, Certain::All | Certain::Eager)
    }
}

impl Definer {
    fn is_sure(&self) -> bool {
        self.sure == Sure::Always
    }

    fn is_sure_there(&self) -> bool {
        self.sure != Sure::No
    }

    fn start(&self) -> u32 {
        self.command.start()
    }
}

/// The constraint whose value `args` of `spec` asks for.
fn constraint_read<'t>(spec: &CommandSpec, args: &'t [String]) -> Option<&'t str> {
    let symbol = spec
        .defines_symbol
        .filter(|symbol| symbol.kind == DefinedSymbolKind::Constraint)?;
    let value = symbol.requires_arg.map(usize::from)?;
    let name = args.get(usize::from(symbol.name_arg))?;
    (args.len() <= value).then_some(name.as_str())
}

/// Whether evaluating an expression evaluates one of its operands.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reached {
    Always,
    Maybe,
    Never,
}

/// The operands of an expression that are not operations, in the order they
/// are written.
struct Operands<'e> {
    found: Vec<(&'e ExprNode, Reached)>,
    policy: FoldPolicy,
    /// Some are missing: they are nested too deep.
    too_deep: bool,
}

impl<'e> Operands<'e> {
    /// Those of `expr`, itself `reached`.
    fn of(expr: &'e ExprNode, reached: Reached, registry: &CommandRegistry) -> Self {
        let mut operands = Self {
            found: Vec::new(),
            policy: FoldPolicy::from_registry(registry),
            too_deep: false,
        };
        operands.visit(expr, reached, false, 0);
        operands
    }

    /// Answers the truth of `expr` if that is `wanted` and constant.
    fn visit(
        &mut self,
        expr: &'e ExprNode,
        reached: Reached,
        wanted: bool,
        depth: u32,
    ) -> Option<bool> {
        if MAX_EXPR_NODE_DEPTH.exceeded(depth) {
            self.too_deep = true;
            return None;
        }
        // An operand is evaluated if `chosen`, or perhaps if that is unknown.
        let given = |chosen: Option<bool>| match chosen {
            Some(true) => reached,
            Some(false) => Reached::Never,
            None if reached == Reached::Never => Reached::Never,
            None => Reached::Maybe,
        };
        let mut operand =
            |expr: &'e ExprNode, reached, wanted| self.visit(expr, reached, wanted, depth + 1);
        match expr {
            ExprNode::Unary {
                op: UnaryOp::Not | UnaryOp::WordNot,
                operand: inner,
            } => return operand(inner, reached, wanted).map(|truth| !truth),
            ExprNode::Binary {
                op: op @ (BinOp::And | BinOp::WordAnd | BinOp::Or | BinOp::WordOr),
                left,
                right,
            } => {
                let settles = matches!(op, BinOp::Or | BinOp::WordOr);
                let left = operand(left, reached, true);
                let right = operand(right, given(left.map(|left| left != settles)), wanted);
                return left.and_then(|left| if left == settles { Some(left) } else { right });
            }
            ExprNode::Ternary {
                condition,
                true_branch,
                false_branch,
            } => {
                let met = operand(condition, reached, true);
                let yes = operand(true_branch, given(met), wanted);
                let no = operand(false_branch, given(met.map(|met| !met)), wanted);
                return met.and_then(|met| if met { yes } else { no });
            }
            ExprNode::Binary { left, right, .. } => {
                operand(left, reached, false);
                operand(right, reached, false);
            }
            ExprNode::Unary { operand: inner, .. } => {
                operand(inner, reached, false);
            }
            ExprNode::Call { args, .. } => {
                for arg in args {
                    operand(arg, reached, false);
                }
            }
            _ => self.found.push((expr, reached)),
        }
        wanted
            .then(|| constant_condition(expr, self.policy))
            .flatten()
    }
}

/// Whether word `index` of `command` is all in braces.
fn is_braced(command: &SegmentedCommand, index: usize) -> bool {
    command.argv[index].kind == TokenType::Str
        && command.single_token_word.get(index) == Some(&true)
}

/// The words of `command`, each up to the next, the last to `end`.
fn word_spans(command: &SegmentedCommand, end: u32) -> Vec<Span> {
    (0..command.argv.len())
        .map(|index| {
            let start = command.argv[index].span.start();
            let next = command.argv.get(index + 1);
            Span::new(
                start,
                next.map_or(end, |token| token.span.start()).max(start),
            )
        })
        .collect()
}

/// The variable tcltest holds the constraint `name` in.
const CONSTRAINT_VALUES: &str = "testConstraints";

/// `text` as tcltest evaluates it: each word in it the value of a constraint.
fn constraint_values(text: &str) -> String {
    let in_name = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.');
    let mut source = String::new();
    let mut rest = text;
    while let Some(start) = rest.find(in_name) {
        let (before, from) = rest.split_at(start);
        let (name, after) = from.split_at(from.find(|c| !in_name(c)).unwrap_or(from.len()));
        source.extend([before, "$", CONSTRAINT_VALUES, "(", name, ")"]);
        rest = after;
    }
    source + rest
}

/// The constraint whose value the variable `name` is.
fn constraint_of(name: &str) -> Option<&str> {
    name.strip_prefix(CONSTRAINT_VALUES)?
        .strip_prefix('(')?
        .strip_suffix(')')
}

/// The text a word quotes, whether or not its span takes in the closer.
fn unbraced(text: &str) -> &str {
    let (inner, closer) = match text.as_bytes().first() {
        Some(b'{') => (&text[1..], '}'),
        Some(b'"') => (&text[1..], '"'),
        _ => return text.trim(),
    };
    inner.strip_suffix(closer).unwrap_or(inner).trim()
}

/// `name` without its element index.
fn base(name: &str) -> &str {
    crate::naming::split_element_ref(name).map_or(name, |(array, _)| array)
}

fn is_constraint_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | ':' | '.'))
}

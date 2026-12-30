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
use std::cell::{OnceCell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};
use tcl_lexer::{Span, TokenType};
use tcl_registry::ArgRole;
use tcl_registry::spec::{CaseListSpec, CommandSpec};
use tcl_syntax::case_list::CaseListShape;
use tcl_syntax::naming::{element_var_name_braced, is_dynamic_word, is_qualified, qualify};

use super::super::helpers::ShippedCommands;
use crate::analyser::Analyser;
use tcl_binding::command_binding::ir::{CommandTokens, Statement};
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::realm::RealmBindingFact;
use tcl_binding::var_refs::{
    command_subst_texts_with_config, scan_var_ref_forms_braced_with_config,
};
use tcl_registry::facts::FactView as Registry;
use tcl_source::segment::{SegmentedCommand, segment_commands_with_offset_and_config};

mod command_scripts;
mod conditions;
mod registrations;
mod replacements;
mod script_index;
mod settled_values;
mod uses;

use conditions::is_constraint_char;
use replacements::SureCall;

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
    /// Whether every command before it in its script is a built-in that runs no
    /// other script.
    leads: bool,
    /// Whether it leaves nothing of the value.
    overwrites: bool,
    /// Whether it is a loop that gives the value to each pass.
    loops: bool,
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
    certain: Certain,
    /// The same, when the procedure it is in runs.
    certain_there: Certain,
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
    /// The writers of a qualified name.
    qualified: FxHashSet<usize>,
    /// The variables a namespace has as its own, and from where.
    declared: FxHashMap<String, u32>,
    /// The calls of the document's own commands that are certain to run.
    calls: Vec<SureCall>,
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
    passed: Vec<(Call, Rc<Uses>)>,
    shifts_frame: bool,
    /// Whether it reaches variables it does not spell.
    reaches_frame: bool,
}

impl Uses {
    fn add(&mut self, name: String, global: bool) {
        if global {
            self.global.insert(name.clone());
        }
        self.names.insert(name);
    }

    /// Record what `call` is given.
    fn pass(&mut self, call: Call, given: Self) {
        self.shifts_frame |= given.shifts_frame;
        self.reaches_frame |= given.reaches_frame;
        self.passed.push((call, Rc::new(given)));
    }

    /// Drop what a procedure's body means locally.
    fn keep_global(&mut self) {
        self.names = std::mem::take(&mut self.global);
        self.named_by.clear();
        for (_, passed) in &mut self.passed {
            if let Some(passed) = Rc::get_mut(passed) {
                passed.keep_global();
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

/// What is known of one document's guards, whichever of its functions asks.
#[derive(Default)]
pub(in crate::analyser::diagnostics) struct GuardCache {
    index: OnceCell<Index>,
    /// The value of each variable the document sets once and never changes.
    flags: OnceCell<FxHashMap<String, String>>,
    /// The variables each definer rests on, by its place in the index.
    rests_on: RefCell<FxHashMap<usize, Rc<Names>>>,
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
}

/// The variable frame the reads asked about run in.
#[derive(Clone, Copy)]
pub(super) struct ReadFrame<'a> {
    /// The document's initial global frame.
    pub(super) initial_global: bool,
    /// Locals bound to another frame's variable.
    pub(super) scope_aliases: &'a HashSet<String>,
}

/// The scripts of one function that run only where a constraint is met.
pub(in crate::analyser::diagnostics) struct ConstrainedScripts<'a> {
    /// Each script's extent with the constraint's word.
    scripts: Vec<(Span, Span)>,
    cache: GuardCache,
    pub(super) shipped: Option<ShippedCommands<'a>>,
}

impl<'a> ConstrainedScripts<'a> {
    pub(in crate::analyser::diagnostics) fn of(
        fu: &tcl_unit::api::FunctionUnit,
        analyser: &Analyser,
        shipped: Option<ShippedCommands<'a>>,
    ) -> Self {
        let mut scripts = Vec::new();
        let registry = analyser.profile_registry();
        for call in super::opaque_lifecycles::OpaqueLifecycle::all(
            fu,
            analyser,
            registry.facts(),
            shipped.as_ref(),
        ) {
            if let Some(guard) = call.constraint {
                scripts.extend(call.scripts.into_iter().map(|script| (script, guard)));
            }
        }
        for statement in fu.cfg.blocks.values().flat_map(|block| &block.statements) {
            let Some(region) = statement.tokens().and_then(CommandTokens::evaluated_body) else {
                continue;
            };
            let Some(constraint) = region.constraint else {
                continue;
            };
            for phase in &region.phases {
                let spans = || phase.script.statements.iter().map(Statement::span);
                let start = spans().map(Span::start).min();
                let end = spans().map(Span::end).max();
                if let (Some(start), Some(end)) = (start, end) {
                    scripts.push((fu.abs_span(Span::new(start, end)), fu.abs_span(constraint)));
                }
            }
        }
        scripts.sort_unstable_by_key(|(script, guard)| (script.start(), guard.start()));
        scripts.dedup();
        Self {
            scripts,
            cache: GuardCache::default(),
            shipped,
        }
    }

    /// Whether the read of `name` at `read` is in a script whose constraint
    /// may be met only where `name` is set.
    pub(super) fn may_bind(
        &self,
        analyser: &Analyser,
        frame: ReadFrame<'_>,
        name: &str,
        read: Span,
    ) -> bool {
        let around = |script: Span| script.start() <= read.start() && read.end() <= script.end();
        let mut constraints = self
            .scripts
            .iter()
            .filter(|(script, _)| around(*script))
            .map(|(_, guard)| *guard)
            .peekable();
        if constraints.peek().is_none() {
            return false;
        }
        let registry = analyser.profile_registry();
        let guards = Guards::new(analyser, registry.facts(), self, frame);
        constraints
            .any(|guard| guards.may_rest_on(guard, name) || guards.may_be_set_with(guard, name))
    }

    /// Whether the script at `script` never runs: its constraint is one the
    /// document registers as false.
    pub(super) fn never_runs(
        &self,
        analyser: &Analyser,
        frame: ReadFrame<'_>,
        script: Span,
    ) -> bool {
        let within = |inner: Span| script.start() <= inner.start() && inner.end() <= script.end();
        let mut constraints = self
            .scripts
            .iter()
            .filter(|(inner, _)| within(*inner))
            .peekable();
        if constraints.peek().is_none() {
            return false;
        }
        let registry = analyser.profile_registry();
        let guards = Guards::new(analyser, registry.facts(), self, frame);
        constraints.any(|&(_, guard)| guards.never_admits(guard))
    }
}

/// The guards of one document's scripts, indexed on first use.
pub(super) struct Guards<'a> {
    analyser: &'a Analyser,
    registry: Registry<'a>,
    cache: &'a GuardCache,
    shipped: Option<&'a ShippedCommands<'a>>,
    /// The function whose reads are asked about.
    frame: ReadFrame<'a>,
}

/// A registration that may be in force, and the word that is its value where
/// it spells one.
type Registration<'a> = (usize, Option<&'a str>);

impl<'a> Guards<'a> {
    pub(super) fn new(
        analyser: &'a Analyser,
        registry: Registry<'a>,
        scripts: &'a ConstrainedScripts<'a>,
        frame: ReadFrame<'a>,
    ) -> Self {
        Self {
            analyser,
            registry,
            cache: &scripts.cache,
            shipped: scripts.shipped.as_ref(),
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

    /// Whether what decides that `name` is set also decides whether `guard`
    /// admits: a branch that asks for the constraint, or for what its value
    /// asks for, or that registers it too.
    fn may_be_set_with(&self, guard: Span, name: &str) -> bool {
        let at = guard.start();
        let index = self.index();
        let registrations: Vec<_> = self
            .slice(guard)
            .split(|c: char| !is_constraint_char(c))
            .filter(|constraint| !constraint.is_empty())
            .map(|constraint| {
                let made = self.registrations(constraint, at, self.is_deferred(at));
                (constraint, made)
            })
            .collect();
        let decides = |scope: usize| {
            let Scope {
                command, namespace, ..
            } = &index.scopes[scope];
            let asked = self.span_uses(*command, Skip::Body(Some(scope)), false, namespace);
            registrations.iter().any(|(constraint, made)| {
                asked.constraints.contains(*constraint)
                    || made.iter().any(|&(id, _)| {
                        index
                            .scopes_of(index.definers[id].scope)
                            .any(|other| other == scope)
                            || !asked.names.is_disjoint(&self.definer_rests_on(id).exact)
                    })
            })
        };
        self.read_at(name, at).iter().any(|name| {
            self.writers_before(name, at).into_iter().any(|id| {
                let writer = &index.definers[id];
                let removed = index
                    .by_variable
                    .get(name)
                    .into_iter()
                    .flatten()
                    .any(|&id| {
                        let other = &index.definers[id];
                        other.role == Role::Destroyer
                            && other.is_sure()
                            && (writer.start()..at).contains(&other.start())
                    });
                !removed && index.scopes_of(writer.scope).any(decides)
            })
        })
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
        Some(tcl_lexer::backslash_subst_in(text, config.escapes))
    }

    /// The words of `head args` that name what it writes.
    fn written(&self, head: &str, args: &[&str]) -> Vec<usize> {
        [ArgRole::VarWrite, ArgRole::LoopVarList]
            .into_iter()
            .flat_map(|role| self.registry.arg_indices_for_role(head, args, role))
            .collect()
    }

    fn builtin(&self, head: &str, at: u32) -> Option<&'a CommandSpec> {
        match self.analyser.head_identities.binding_at(head, at) {
            RealmBindingFact::Unchanged => self.shipped_here(head),
            RealmBindingFact::Command(target) => self.shipped_here(target),
            RealmBindingFact::Rebound => self.shipped?.spec(head),
        }
    }

    /// The document's own dialect's `name`, ahead of another's.
    fn shipped_here(&self, name: &str) -> Option<&'a CommandSpec> {
        self.registry
            .get_for_surface(name, self.registry.own_surface_query())
            .or_else(|| self.registry.get(name))
    }
}

fn shape(case: &CaseListSpec) -> CaseListShape<'_> {
    CaseListShape {
        clause_flags: case.clause_flags,
        clause_value_flags: case.clause_value_flags,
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

/// The text a word quotes, whether or not its span takes in the closer.
fn unbraced(text: &str) -> &str {
    let (inner, closer) = match text.as_bytes().first() {
        Some(b'{') => (&text[1..], '}'),
        Some(b'"') => (&text[1..], '"'),
        _ => return text,
    };
    inner.strip_suffix(closer).unwrap_or(inner)
}

/// `name` without its element index.
pub(super) fn base(name: &str) -> &str {
    tcl_lexer::variable_names::split_element_ref(name).map_or(name, |(array, _)| array)
}

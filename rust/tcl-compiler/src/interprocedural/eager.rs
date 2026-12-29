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

//! When the module's load may first run each of its procedures, and where
//! each one's `proc` statement surely runs — the one fact the instance
//! lifecycle proof ([`super::global_instance_classes`]) and the completion
//! proof read.
//!
//! The load is the top-level script in source order with the bodies it runs
//! where it runs them: a `namespace eval` or `apply` body, and a method body,
//! taken at its own place, which no call to it can precede. A statement may
//! run procedures of the module by name — its head, the commands its words
//! substitute, and a script or command prefix its command runs before it
//! returns (a registry [`ScriptTiming::SameInvocation`] position) — and a
//! procedure may run at each statement that names it, and at each run of a
//! procedure that names it. A callback a command stores runs
//! after the load. A statement may also run a procedure no name shows: a
//! computed head, a computed script run at once, a word the walk cannot
//! read, a sourced file, or a command neither a procedure of the module nor
//! one the registry describes (a renamed or aliased procedure, an object, a
//! command `unknown` supplies); from the first such statement, or the first
//! run of a procedure whose body holds one, any procedure may run.

use std::collections::{BTreeSet, HashMap, HashSet};

use tcl_lexer::Span;
use tcl_registry::completion::CompletionCode;
use tcl_registry::hooks::{AnalyserHookId, LoweringHookId};
use tcl_registry::registry::ExactInvocationCompletion;
use tcl_registry::{ArgRole, CommandRegistry, ScriptTiming, Traits};

use crate::depth_guard::MAX_BRACKET_TEXT_DEPTH;
use crate::ir::{CommandTokens, ExecutionNamespace, Module, Script, Statement, WordExpr, WordPart};
use crate::ir_helpers::CommandWord;

/// Where the load may first run each procedure of the module.
#[derive(Debug, Clone, Default)]
pub(crate) struct EagerInvocations {
    /// Each procedure the load may run by name, with the position of every
    /// statement that may run it.
    named: HashMap<String, BTreeSet<u32>>,
    /// The first position from which the load may run a procedure no name
    /// shows.
    unnamed_from: Option<u32>,
}

impl EagerInvocations {
    /// The fact for `ir_module`, its commands read from `registry`.
    #[must_use]
    pub(crate) fn of(ir_module: &Module, registry: &CommandRegistry) -> Self {
        Self::walked(ir_module, registry, Callbacks::AfterTheLoad)
    }

    /// [`Self::of`] where a callback may run from the statement that stores
    /// it: `update`, `vwait` and every other entry to the event loop run due
    /// callbacks during the load, and no registry fact names those entries.
    #[must_use]
    pub(crate) fn with_callbacks_where_stored(
        ir_module: &Module,
        registry: &CommandRegistry,
    ) -> Self {
        Self::walked(ir_module, registry, Callbacks::WhereStored)
    }

    fn walked(ir_module: &Module, registry: &CommandRegistry, callbacks: Callbacks) -> Self {
        let known: HashSet<String> = ir_module.procedures.keys().cloned().collect();
        let units: Vec<Span> = ir_module
            .body_units
            .values()
            .map(|unit| unit.span)
            .collect();
        let walk = Walk {
            registry,
            config: crate::dynamic_names::lexer_config_for(registry),
            known: &known,
            units: &units,
            callbacks,
            purpose: Purpose::LoadOrder,
        };
        let owner = |span: Span| -> Option<&str> {
            ir_module
                .procedures
                .iter()
                .filter(|(_, procedure)| encloses(procedure.span, span))
                .min_by_key(|(_, procedure)| procedure.span.end() - procedure.span.start())
                .map(|(qname, _)| qname.as_str())
        };

        let mut load = Self::default();
        let mut at = |script: &Script, namespace: &ExecutionNamespace| {
            crate::ir::for_each_statement(script, &mut |stmt| {
                let mut reach = Reach::default();
                walk.statement(stmt, namespace, &mut reach);
                load.note(stmt.span().start(), reach);
            });
        };
        let top_namespace = ExecutionNamespace::exact(ir_module.top_level_command_namespace());
        at(&ir_module.top_level, &top_namespace);
        for unit in ir_module.body_units.values() {
            if owner(unit.span).is_none() {
                at(
                    &unit.body,
                    &ExecutionNamespace::exact(unit.execution_namespace.as_str()),
                );
            }
        }
        for method in ir_module.methods.values() {
            at(&method.body, &method.execution_namespace);
        }

        // What each procedure's own runs reach: its body and the bodies
        // lowering registered inside it.
        let mut bodies: HashMap<&str, Reach> = HashMap::new();
        for (qname, procedure) in &ir_module.procedures {
            let reach = bodies.entry(qname.as_str()).or_default();
            let namespace = ExecutionNamespace::exact(procedure.execution_namespace.as_str());
            crate::ir::for_each_statement(&procedure.body, &mut |stmt| {
                walk.statement(stmt, &namespace, reach);
            });
        }
        for unit in ir_module.body_units.values() {
            if let Some(owner) = owner(unit.span) {
                let reach = bodies.entry(owner).or_default();
                let namespace = ExecutionNamespace::exact(unit.execution_namespace.as_str());
                crate::ir::for_each_statement(&unit.body, &mut |stmt| {
                    walk.statement(stmt, &namespace, reach);
                });
            }
        }

        let mut changed = true;
        while changed {
            changed = false;
            for (caller, reach) in &bodies {
                let Some(positions) = load.named.get(*caller).cloned() else {
                    continue;
                };
                for callee in &reach.named {
                    let runs = load.named.entry(callee.clone()).or_default();
                    let known = runs.len();
                    runs.extend(&positions);
                    changed |= runs.len() != known;
                }
            }
        }
        for (caller, reach) in &bodies {
            if reach.unnamed
                && let Some(position) = load.named(caller)
            {
                load.unnamed_from =
                    Some(load.unnamed_from.map_or(position, |old| old.min(position)));
            }
        }
        load
    }

    /// Record what the statement at `position` may run.
    fn note(&mut self, position: u32, reach: Reach) {
        for target in reach.named {
            self.named.entry(target).or_default().insert(position);
        }
        if reach.unnamed {
            self.unnamed_from = Some(self.unnamed_from.map_or(position, |old| old.min(position)));
        }
    }

    /// The first position at which the load may run `qname` by name, or
    /// `None` where only a callback runs it — the instance lifecycle proof's
    /// reading.
    #[must_use]
    pub(crate) fn named(&self, qname: &str) -> Option<u32> {
        self.named.get(qname)?.first().copied()
    }

    /// The position of every statement from which the load may run `qname`
    /// by name, first to last; none where only a callback runs it.
    pub(crate) fn runs(&self, qname: &str) -> impl Iterator<Item = u32> + '_ {
        self.named.get(qname).into_iter().flatten().copied()
    }

    /// The first position at which the load may run `qname` at all: by name,
    /// or from the first statement that may run a procedure no name shows.
    /// `None` where only a callback runs it, after the load.
    #[must_use]
    pub(crate) fn may_run_from(&self, qname: &str) -> Option<u32> {
        match (self.named(qname), self.unnamed_from) {
            (Some(named), Some(unnamed)) => Some(named.min(unnamed)),
            (named, unnamed) => named.or(unnamed),
        }
    }
}

/// The definition reach of the module's procedures: where each one's
/// `proc` statement surely runs, and where the load may first run each.
pub(crate) struct DefinitionReach {
    invocations: EagerInvocations,
    points: HashMap<String, u32>,
}

impl DefinitionReach {
    /// The reach for `ir_module`, its commands read from `registry`.
    #[must_use]
    pub(crate) fn of(ir_module: &Module, registry: &CommandRegistry) -> Self {
        Self {
            invocations: EagerInvocations::of(ir_module, registry),
            points: definition_points(ir_module),
        }
    }

    /// [`Self::of`] for [`Self::body_runs_after`], where a stored callback
    /// may run from where it is stored
    /// ([`EagerInvocations::with_callbacks_where_stored`]).
    #[must_use]
    pub(crate) fn of_bodies(ir_module: &Module, registry: &CommandRegistry) -> Self {
        Self {
            invocations: EagerInvocations::with_callbacks_where_stored(ir_module, registry),
            points: definition_points(ir_module),
        }
    }

    /// Where the load may first run each procedure.
    #[must_use]
    pub(crate) const fn invocations(&self) -> &EagerInvocations {
        &self.invocations
    }

    /// The source position after which `qname`'s body, defined by the
    /// statement at `definition`, may first run: the definition itself, for
    /// one the load may not surely run or may run at once; just before the
    /// first later statement that may run it, a stored callback counted from
    /// where it is stored in a reach built by [`Self::of_bodies`]; or
    /// `u32::MAX`, past the whole load, where nothing in the load runs it.
    /// No body runs before its procedure is invoked, so the command bindings
    /// it may see are those after this position (#2407).
    #[must_use]
    pub(crate) fn body_runs_after(&self, qname: &str, definition: u32) -> u32 {
        if self.points.get(qname) != Some(&definition) {
            return definition;
        }
        self.invocations
            .may_run_from(qname)
            .map_or(u32::MAX, |from| definition.max(from.saturating_sub(1)))
    }

    /// Whether `procedure`'s `proc` statement surely ran before the load may
    /// first run `runner`; a runner only a callback runs takes every
    /// definition the load surely runs.
    #[must_use]
    pub(crate) fn defined(&self, procedure: &str, runner: &str) -> bool {
        self.points.get(procedure).is_some_and(|&at| {
            self.invocations
                .may_run_from(runner)
                .is_none_or(|from| at < from)
        })
    }

    /// State each summary's definition reach: where its definition runs, and
    /// which of its callees are defined before it may first run.
    pub(crate) fn state(&self, procedures: &mut HashMap<String, super::ProcSummary>) {
        for (qname, summary) in procedures {
            summary.defined_at = self.points.get(qname).copied();
            summary.defined_callees = summary
                .direct_calls
                .iter()
                .filter(|callee| self.defined(callee, qname))
                .cloned()
                .collect();
        }
    }
}

/// Where each procedure's `proc` statement surely runs at load: a direct
/// statement of the top level, or of a `namespace eval` body that is one,
/// before any `return` that may end the script or body around it.
#[must_use]
pub(crate) fn definition_points(ir_module: &Module) -> HashMap<String, u32> {
    let by_span: HashMap<Span, &str> = ir_module
        .procedures
        .iter()
        .map(|(qname, procedure)| (procedure.span, qname.as_str()))
        .collect();
    let mut points = HashMap::new();
    let top = direct_definitions(&ir_module.top_level, &by_span, &mut points);
    for statement in &ir_module.top_level.statements {
        let span = statement.span();
        if top.is_some_and(|end| span.start() >= end) {
            break;
        }
        if !matches!(statement, Statement::Barrier { .. }) {
            continue;
        }
        // The body a `namespace eval` runs is the widest unit the statement
        // holds; an `apply` lambda's is no `namespace eval` of the top level.
        let body = ir_module
            .body_units
            .iter()
            .filter(|(_, unit)| encloses(span, unit.span))
            .max_by_key(|(_, unit)| unit.span.end() - unit.span.start());
        if let Some((qname, unit)) = body
            && !ir_module.lambda_body_units.contains(qname)
        {
            direct_definitions(&unit.body, &by_span, &mut points);
        }
    }
    points
}

/// Record each procedure `script` defines by a direct statement before its
/// first `return`, and answer that `return`'s position.
fn direct_definitions(
    script: &Script,
    by_span: &HashMap<Span, &str>,
    points: &mut HashMap<String, u32>,
) -> Option<u32> {
    let mut end: Option<u32> = None;
    crate::ir::for_each_statement(script, &mut |statement| {
        if matches!(statement, Statement::Return { .. }) {
            let position = statement.span().start();
            end = Some(end.map_or(position, |old| old.min(position)));
        }
    });
    for statement in &script.statements {
        let span = statement.span();
        if end.is_some_and(|end| span.start() >= end) {
            break;
        }
        if let Some(qname) = by_span.get(&span) {
            points.insert((*qname).to_owned(), span.start());
        }
    }
    end
}

/// Whether `outer` holds `inner`.
fn encloses(outer: Span, inner: Span) -> bool {
    outer.start() <= inner.start() && inner.end() <= outer.end() && outer != inner
}

/// What may run while a statement of the module does, read statement by
/// statement rather than over the load.
pub(crate) struct RunWindow<'a> {
    module: &'a Module,
    registry: &'a CommandRegistry,
    config: tcl_lexer::LexerConfig,
    known: HashSet<String>,
    units: Vec<Span>,
    /// What each procedure's own statements may run.
    bodies: HashMap<&'a str, Reach>,
    /// What the callbacks the module stores anywhere may run, whenever the
    /// event loop, a trace or an alias runs them.
    stored: Reach,
    /// Some statement anywhere may run code no name shows.
    opaque: bool,
}

impl<'a> RunWindow<'a> {
    #[must_use]
    pub(crate) fn of(module: &'a Module, registry: &'a CommandRegistry) -> Self {
        let mut window = Self {
            module,
            registry,
            config: crate::dynamic_names::lexer_config_for(registry),
            known: module.procedures.keys().cloned().collect(),
            units: module.body_units.values().map(|unit| unit.span).collect(),
            bodies: HashMap::new(),
            stored: Reach::default(),
            opaque: false,
        };
        let mut stored = Reach::default();
        let mut bodies = HashMap::new();
        let mut opaque = false;
        for (qname, procedure) in &module.procedures {
            let namespace = ExecutionNamespace::exact(procedure.execution_namespace.as_str());
            let own = window.script_reach(&procedure.body, &namespace, &mut stored);
            bodies.insert(qname.as_str(), own);
        }
        for unit in module.body_units.values() {
            let namespace = ExecutionNamespace::exact(unit.execution_namespace.as_str());
            let own = window.script_reach(&unit.body, &namespace, &mut stored);
            opaque |= own.unnamed;
            if let Some(owner) = window.owner(unit.span) {
                bodies.entry(owner).or_default().extend(&own);
            }
        }
        for method in module.methods.values() {
            let namespace = &method.execution_namespace;
            opaque |= window
                .script_reach(&method.body, namespace, &mut stored)
                .unnamed;
        }
        let top = ExecutionNamespace::exact(module.top_level_command_namespace());
        opaque |= window
            .script_reach(&module.top_level, &top, &mut stored)
            .unnamed;
        window.opaque =
            opaque || stored.unnamed || bodies.values().any(|body: &Reach| body.unnamed);
        window.bodies = bodies;
        window.stored = window.closed(stored);
        window
    }

    /// What the callbacks stored anywhere may run, through every procedure
    /// they call.
    #[must_use]
    pub(crate) const fn stored(&self) -> &Reach {
        &self.stored
    }

    /// Whether the module may run code it does not show, such as a sourced
    /// file or a computed command, at any time.
    #[must_use]
    pub(crate) const fn opaque(&self) -> bool {
        self.opaque
    }

    /// The procedure `head` names, run in `namespace`.
    #[must_use]
    pub(crate) fn target(&self, head: &str, namespace: &ExecutionNamespace) -> Option<String> {
        self.walk(Callbacks::AfterTheLoad).target(head, namespace)
    }

    /// The procedure whose body most tightly holds `span`.
    #[must_use]
    pub(crate) fn owner(&self, span: Span) -> Option<&'a str> {
        self.module
            .procedures
            .iter()
            .filter(|(_, procedure)| encloses(procedure.span, span))
            .min_by_key(|(_, procedure)| procedure.span.end() - procedure.span.start())
            .map(|(qname, _)| qname.as_str())
    }

    /// What `statement`, run in `namespace`, runs by itself: the statements
    /// and bodies it holds with it, and no procedure's body.
    #[must_use]
    pub(crate) fn statement(&self, statement: &Statement, namespace: &ExecutionNamespace) -> Reach {
        let mut ignored = Reach::default();
        let span = statement.span();
        let script = Script {
            statements: vec![statement.clone()],
            ..Script::default()
        };
        let mut reach = self.script_reach(&script, namespace, &mut ignored);
        let owner = self.owner(span);
        for unit in self.module.body_units.values() {
            if (unit.span == span || encloses(span, unit.span)) && self.owner(unit.span) == owner {
                let namespace = ExecutionNamespace::exact(unit.execution_namespace.as_str());
                reach.extend(&self.script_reach(&unit.body, &namespace, &mut ignored));
            }
        }
        reach
    }

    /// `reach` with what every procedure it names runs in turn. How those
    /// procedures return stays theirs, but for a code they hand their caller.
    #[must_use]
    pub(crate) fn closed(&self, mut reach: Reach) -> Reach {
        let mut pending: Vec<String> = reach.named.iter().cloned().collect();
        while let Some(name) = pending.pop() {
            let Some(body) = self.bodies.get(name.as_str()) else {
                continue;
            };
            reach.unnamed |= body.unnamed;
            reach.returns |= body.returns_code;
            for callee in &body.named {
                if reach.named.insert(callee.clone()) {
                    pending.push(callee.clone());
                }
            }
        }
        reach
    }

    /// What the statements of `script` run at once; what they only store
    /// goes to `stored`.
    fn script_reach(
        &self,
        script: &Script,
        namespace: &ExecutionNamespace,
        stored: &mut Reach,
    ) -> Reach {
        let now = self.walk(Callbacks::AfterTheLoad);
        let later = self.walk(Callbacks::WhereStored);
        let mut reach = Reach::default();
        crate::ir::for_each_statement(script, &mut |statement| {
            let mut own = Reach::default();
            now.statement(statement, namespace, &mut own);
            own.returns |= matches!(statement, Statement::Return { .. });
            let mut all = Reach::default();
            later.statement(statement, namespace, &mut all);
            stored
                .named
                .extend(all.named.difference(&own.named).cloned());
            stored.unnamed |= all.unnamed && !own.unnamed;
            reach.extend(&own);
        });
        reach
    }

    fn walk(&self, callbacks: Callbacks) -> Walk<'_> {
        Walk {
            registry: self.registry,
            config: self.config,
            known: &self.known,
            units: &self.units,
            callbacks,
            purpose: Purpose::Window,
        }
    }
}

/// What a statement may run: the procedures it names, and whether it may run
/// one no name shows.
#[derive(Debug, Clone, Default)]
pub(crate) struct Reach {
    pub(crate) named: HashSet<String>,
    pub(crate) unnamed: bool,
    /// It may run a `return` or `tailcall` that leaves the procedure around
    /// it. Read only with [`Purpose::Window`].
    pub(crate) returns: bool,
    /// A procedure holding it may complete with a code of its caller's.
    /// Read only with [`Purpose::Window`].
    pub(crate) returns_code: bool,
}

impl Reach {
    fn extend(&mut self, other: &Self) {
        self.named.extend(other.named.iter().cloned());
        self.unnamed |= other.unnamed;
        self.returns |= other.returns;
        self.returns_code |= other.returns_code;
    }
}

/// What the walk's reader asks of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Purpose {
    /// Where the load may first run each procedure.
    LoadOrder,
    /// Everything of this interpreter that may run while a stretch of
    /// statements does: a script a child interpreter runs names the child's
    /// own commands, and a coroutine command may let any code run.
    Window,
}

/// When a callback a command stores may run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Callbacks {
    /// After the load, the reading of the instance lifecycle and completion
    /// proofs.
    AfterTheLoad,
    /// From the statement that stores it, as an event-loop entry in the
    /// load may run it.
    WhereStored,
}

/// The walk over what a statement runs before it completes.
struct Walk<'a> {
    registry: &'a CommandRegistry,
    config: tcl_lexer::LexerConfig,
    known: &'a HashSet<String>,
    /// The bodies lowering registered as units of their own, whose
    /// statements the fact visits in place of the words that hold them.
    units: &'a [Span],
    callbacks: Callbacks,
    purpose: Purpose,
}

/// One command a statement runs, as the walk reads it.
struct Invocation<'w> {
    /// The head as written, which names a procedure of the module.
    head: &'w str,
    /// The command the head resolves to, which the registry describes.
    command: &'w str,
    args: &'w [String],
    /// Whether each argument is literal text.
    literal: &'w [bool],
    /// Whether an argument expands, so no position can be read.
    expands: bool,
    /// Whether a unit of its own holds the code its words carry.
    held: bool,
}

impl Walk<'_> {
    fn target(&self, head: &str, namespace: &ExecutionNamespace) -> Option<String> {
        super::resolve_internal_call_in_namespace(head, namespace.for_head(head)?, |qname| {
            self.known.contains(qname)
        })
    }

    /// What `stmt`, run in `namespace`, may run: its own command and the
    /// commands its words substitute. The statements nested in it are
    /// visited apart.
    fn statement(&self, stmt: &Statement, namespace: &ExecutionNamespace, reach: &mut Reach) {
        let substitutions = crate::ir_helpers::evaluated_command_substitutions(stmt, self.registry);
        reach.unnamed |= substitutions.opaque;
        for words in substitutions.all_commands() {
            self.recovered(words, namespace, reach);
        }
        let (Statement::Call {
            command,
            canonical_command,
            args,
            tokens,
            span,
            ..
        }
        | Statement::Barrier {
            command,
            canonical_command,
            args,
            tokens,
            span,
            ..
        }) = stmt
        else {
            return;
        };
        let words = tokens.as_ref().map(|tokens| tokens.word_exprs.as_slice());
        if words
            .and_then(<[WordExpr]>::first)
            .is_some_and(|head| !is_literal(head))
        {
            reach.unnamed = true;
            return;
        }
        let literal: Vec<bool> = words.map_or_else(
            || vec![false; args.len()],
            |words| words.iter().skip(1).map(is_literal).collect(),
        );
        let held = matches!(stmt, Statement::Barrier { .. })
            && self.units.iter().any(|unit| encloses(*span, *unit));
        self.invocation(
            &Invocation {
                head: command,
                command: canonical_command.as_deref().unwrap_or(command),
                args,
                literal: &literal,
                expands: words.is_some_and(|words| {
                    words
                        .iter()
                        .any(|word| matches!(word, WordExpr::Expand { .. }))
                }),
                held,
            },
            namespace,
            0,
            reach,
        );
    }

    /// A command a substitution runs.
    fn recovered(&self, words: &[CommandWord], namespace: &ExecutionNamespace, reach: &mut Reach) {
        let Some((head, args)) = words.split_first() else {
            return;
        };
        if head.substituted || head.expanded {
            reach.unnamed = true;
            return;
        }
        let texts: Vec<String> = args.iter().map(|word| word.text.clone()).collect();
        let literal: Vec<bool> = args.iter().map(|word| !word.substituted).collect();
        self.invocation(
            &Invocation {
                head: &head.text,
                command: &head.text,
                args: &texts,
                literal: &literal,
                expands: args.iter().any(|word| word.expanded),
                held: false,
            },
            namespace,
            0,
            reach,
        );
    }

    /// What one command runs before it returns: the procedure it names, the
    /// procedure an invoker names, a sourced file, and each script or command
    /// prefix it runs at once. A command neither a procedure of the module
    /// nor one the registry describes may run any procedure: a procedure
    /// renamed (`rename runner early`) or aliased, an object, or a command
    /// the `unknown` handler or a package supplies.
    fn invocation(
        &self,
        call: &Invocation<'_>,
        namespace: &ExecutionNamespace,
        depth: u32,
        reach: &mut Reach,
    ) {
        match self.target(call.head, namespace) {
            Some(target) => {
                reach.named.insert(target);
            }
            None if namespace.for_head(call.head).is_none()
                || self.registry.get(call.command).is_none() =>
            {
                reach.unnamed = true;
            }
            None => {}
        }
        let args: Vec<&str> = call.args.iter().map(String::as_str).collect();
        let traits = self.registry.invocation_traits(call.command, &args, None);
        if self.purpose == Purpose::Window {
            reach.unnamed |= traits.contains(Traits::COROUTINE_PRIMITIVE);
            self.exits(call, &args, traits, reach);
            if self.runs_in_child(call, &args) {
                return;
            }
        }
        if traits.contains(Traits::SOURCES_FILE) {
            reach.unnamed = true;
        }
        if traits.contains(Traits::INVOKES_USER_PROC)
            && let Some(name) = call.args.first()
        {
            if let Some(target) = self.target(name, namespace) {
                reach.named.insert(target);
            } else if namespace.for_head(name).is_none() {
                reach.unnamed = true;
            }
        }
        if call.held
            || traits.intersects(Traits::DEFINES_PROCEDURE.union(Traits::BODY_RUNS_IN_OWN_FRAME))
        {
            return;
        }
        for role in [
            ArgRole::Body,
            ArgRole::CommandPrefix,
            ArgRole::LambdaLiteral,
        ] {
            for index in self
                .registry
                .arg_indices_for_role(call.command, &args, role)
            {
                if call.expands {
                    reach.unnamed = true;
                    return;
                }
                let runs = match self
                    .registry
                    .script_timing(call.command, &args, index, None)
                {
                    Some(ScriptTiming::SameInvocation | ScriptTiming::ConditionalInvocation) => {
                        true
                    }
                    Some(ScriptTiming::ReferenceOnly) => false,
                    Some(ScriptTiming::Deferred) | None => self.callbacks == Callbacks::WhereStored,
                };
                if !runs {
                    continue;
                }
                match call.args.get(index) {
                    Some(text)
                        if role != ArgRole::LambdaLiteral
                            && call.literal.get(index).copied().unwrap_or(false) =>
                    {
                        self.script(text, namespace, depth + 1, reach);
                    }
                    _ => reach.unnamed = true,
                }
            }
        }
    }

    /// Note how `call` may leave the procedure around it. An error ends every
    /// path up to a `catch`, so a statement after it is no path's concern.
    fn exits(&self, call: &Invocation<'_>, args: &[&str], traits: Traits, reach: &mut Reach) {
        if !traits.intersects(Traits::TERMINATES_BLOCK | Traits::REPLACES_FRAME) {
            return;
        }
        let literal = !call.expands && call.literal.iter().all(|&literal| literal);
        let reads_options = self
            .registry
            .resolve_call(call.command, args, None)
            .and_then(|resolved| resolved.lowering_hook)
            == Some(LoweringHookId::Return);
        let ends = (literal || !reads_options)
            && matches!(
                self.registry
                    .exact_invocation_completion(call.command, args, None),
                Some(
                    ExactInvocationCompletion::Tcl(CompletionCode::Error)
                        | ExactInvocationCompletion::ProcessExit
                )
            );
        if ends {
            return;
        }
        reach.returns = true;
        reach.returns_code |= call.expands || call.args.len() > 1;
    }

    /// Whether `call` runs its script in a child interpreter.
    fn runs_in_child(&self, call: &Invocation<'_>, args: &[&str]) -> bool {
        call.literal.get(1) == Some(&true)
            && args
                .get(1)
                .is_some_and(|path| !path.bytes().all(tcl_syntax::list::is_list_space))
            && self
                .registry
                .resolve_call(call.command, args, None)
                .and_then(|resolved| resolved.analyser_hook)
                == Some(AnalyserHookId::InterpEval)
    }

    /// What a script run at once runs, command by command.
    fn script(&self, text: &str, namespace: &ExecutionNamespace, depth: u32, reach: &mut Reach) {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            reach.unnamed = true;
            return;
        }
        let commands =
            crate::segmenter::segment_commands_with_offset_and_config(text, 0, self.config);
        let map = tcl_lexer::SourceMap::new(text);
        for command in &commands {
            if command.is_partial {
                reach.unnamed = true;
                continue;
            }
            let tokens = CommandTokens::from_segmented(&map, self.config, command);
            self.words(&tokens.word_exprs, namespace, depth, reach);
        }
    }

    /// One command of a script: the commands its words substitute, then the
    /// command itself.
    fn words(
        &self,
        words: &[WordExpr],
        namespace: &ExecutionNamespace,
        depth: u32,
        reach: &mut Reach,
    ) {
        for word in words {
            self.substitutions(word, namespace, depth, reach);
        }
        let Some((head, args)) = words.split_first() else {
            return;
        };
        let (WordExpr::Literal { text, .. } | WordExpr::BracedLiteral { text, .. }) = head else {
            reach.unnamed = true;
            return;
        };
        let texts: Vec<String> = args.iter().map(WordExpr::legacy_text).collect();
        let literal: Vec<bool> = args.iter().map(is_literal).collect();
        self.invocation(
            &Invocation {
                head: text,
                command: text,
                args: &texts,
                literal: &literal,
                expands: args
                    .iter()
                    .any(|word| matches!(word, WordExpr::Expand { .. })),
                held: false,
            },
            namespace,
            depth,
            reach,
        );
    }

    /// The commands `word` substitutes.
    fn substitutions(
        &self,
        word: &WordExpr,
        namespace: &ExecutionNamespace,
        depth: u32,
        reach: &mut Reach,
    ) {
        match word {
            WordExpr::CommandSubstitution { spelling, .. } => {
                self.bracket(spelling, namespace, depth, reach);
            }
            WordExpr::Template { parts, .. } => {
                for part in parts {
                    match part {
                        WordPart::CommandSubstitution { spelling, .. } => {
                            self.bracket(spelling, namespace, depth, reach);
                        }
                        WordPart::Opaque { .. } => reach.unnamed = true,
                        WordPart::Text { .. } | WordPart::Variable { .. } => {}
                    }
                }
            }
            WordExpr::Expand { word, .. } => self.substitutions(word, namespace, depth, reach),
            WordExpr::Opaque { .. } => reach.unnamed = true,
            WordExpr::Literal { .. }
            | WordExpr::BracedLiteral { .. }
            | WordExpr::Variable { .. } => {}
        }
    }

    /// The script a `[…]` substitution runs.
    fn bracket(
        &self,
        spelling: &str,
        namespace: &ExecutionNamespace,
        depth: u32,
        reach: &mut Reach,
    ) {
        match spelling
            .strip_prefix('[')
            .and_then(|inner| inner.strip_suffix(']'))
        {
            Some(inner) => self.script(inner, namespace, depth + 1, reach),
            None => reach.unnamed = true,
        }
    }
}

/// Whether `word` is literal text.
const fn is_literal(word: &WordExpr) -> bool {
    matches!(
        word,
        WordExpr::Literal { .. } | WordExpr::BracedLiteral { .. }
    )
}

#[cfg(test)]
mod tests {
    use super::EagerInvocations;
    use crate::ir::ExecutionNamespace;
    use crate::lowering::lower_script_module_for_bytecode;
    use tcl_lexer::LexerConfig;
    use tcl_registry::model::ingress::static_context_for;

    #[test]
    fn eager_invocations_resolve_heads_in_the_runtime_script_namespace() {
        let source = "proc ::run {} {return global}\nproc run {} {return worker}\nrun\n::run\n";
        let context = static_context_for("tcl9.0");
        let module = lower_script_module_for_bytecode(
            source,
            "worker",
            context.commands(),
            LexerConfig::for_profile(context.commands().profile()),
            context.commands().profile(),
            false,
        );
        assert_eq!(module.top_level_namespace, "::worker");
        let position = |command| {
            u32::try_from(source.find(command).expect("test call") + 1).expect("test call offset")
        };
        let eager = EagerInvocations::of(&module, context.commands());
        assert_eq!(eager.named("::worker::run"), Some(position("\nrun\n")));
        assert_eq!(eager.named("::run"), Some(position("\n::run\n")));
    }

    #[test]
    fn eager_invocations_keep_nested_scripts_distinct_from_the_method_namespace() {
        let source = r"namespace eval ::worker {}
proc ::run {} {return global}
proc ::worker::run {} {return worker}
oo::class create Example {
    method invoke {} {
        run
        ::run
        ::namespace eval ::worker {run}
    }
}
";
        let context = static_context_for("tcl9.0");
        let module = lower_script_module_for_bytecode(
            source,
            "",
            context.commands(),
            LexerConfig::for_profile(context.commands().profile()),
            context.commands().profile(),
            false,
        );
        let method = module.methods.values().next().expect("retained method");
        assert_eq!(
            method.execution_namespace,
            ExecutionNamespace::RuntimeSelected
        );
        let position = |prefix: &str| {
            u32::try_from(source.find(prefix).expect("test call") + prefix.len())
                .expect("test call offset")
        };
        let eager = EagerInvocations::of(&module, context.commands());
        assert_eq!(
            eager.runs("::worker::run").collect::<Vec<_>>(),
            [position("        ::namespace eval ::worker {")],
        );
        assert_eq!(
            eager.runs("::run").collect::<Vec<_>>(),
            [position("        run\n        ")],
            "relative method heads must not resolve in the global namespace",
        );
    }
}

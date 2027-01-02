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

//! The W210 read verdict: whether one read of a variable may find it absent.
//!
//! [`Analyser::read_verdict`] is the one place that decides it. Every read
//! W210 considers — a statement or branch-condition use the def-use chains
//! record, and a `return` value's read, which they do not — is put to it as a
//! [`Read`], against the function's [`ReadFrame`]. The verdict reads the
//! existence rung ([`crate::compilation_unit::FunctionUnit::existence`]) for
//! the last word, the `info exists` / `array exists` / `dict` guards, the
//! element keys ([`crate::naming::element_key`]), the `unset`s
//! after a guard, the frame's links and aliases, and the
//! [`crate::unseen_effects::Policy::Lenient`] view of code the module cannot
//! see. The same verdict answers W213 for a destroying read. See
//! `docs/design/compiler/w210-read-verdict.md`.

use std::collections::HashSet;

use rustc_hash::FxHashMap;
use tcl_lexer::Span;
use tcl_registry::value_transfer::{BindingKind, DomainFact, Existence, FactView};

use super::super::helpers::{
    PhiUndefCtx, PhiUndefMemo, UndefSuppression, phi_can_undef, version_read_in,
};
use super::ordered_guards::Guards;
use super::ordered_scripts::{Replayed, SettledReads};
use super::same_frame_links;
use super::{
    ArrayDefaults, array_base_may_be_defined, barrier_body_locally_sets,
    computed_command_is_given_the_name, computed_command_may_have_bound, embedded_cell_update_read,
    is_existence_query_word, may_define_at, reads_only_array_base, reportable,
    statement_is_synthetic_effect, substituted_before_it_is_set, unbound_element_base,
    use_site_safe_initialises,
};
use crate::analyser::state::Analyser;
use crate::cfg::{BlockId, Terminator};
use crate::compilation_unit::{ExistencePoint, FunctionUnit};
use crate::def_use::{DefKind, DefUseChain};
use crate::ir::Statement;
use crate::realm::HeadVerdict;
use crate::ssa::{UseClass, Version};
use crate::unseen_effects::UnseenView;
use crate::var_refs::{VarReferenceScanner, VarScanOptions};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::analyser::diagnostics) enum TraceEvidence {
    Possible,
    ModuleTraceFree,
    TopLevelTraceFree,
}

/// What the verdict reads about one function's frame, built once per
/// function by the dispatcher.
pub(in crate::analyser::diagnostics) struct ReadFrame<'a> {
    /// The body runs in the document's initial global frame.
    pub initial_global: bool,
    /// Namespace used by bare command names in this frame.
    pub execution_namespace: &'a str,
    pub trace_evidence: TraceEvidence,
    /// The document's test guards, shared by its functions.
    pub guards: &'a super::GuardCache,
    /// Locals the registry says alias the global namespace (`global name`).
    pub global_aliases: &'a HashSet<String>,
    /// Every name the function assigns, for the "did you mean" suffix.
    pub defined_vars: &'a HashSet<String>,
    /// Locals bound to another frame's variable (`global`, `variable`,
    /// `upvar`, `namespace upvar`), literal or computed target.
    pub scope_aliases: &'a HashSet<String>,
    /// Names bound at entry by something the function cannot show: a
    /// procedure of the module that writes the global, a method's instance
    /// variables, a `pkgIndex.tcl` `dir`, a name handed to an opaque callee.
    pub extra_known_defined: &'a HashSet<String>,
    /// The procedure's own parameters.
    pub params: HashSet<&'a str>,
    /// The blocks the solver found executable (every block when it found
    /// none).
    pub considered: &'a HashSet<BlockId>,
    /// The name-level facts and undef-origin indices of the function.
    pub supp: &'a UndefSuppression,
    /// Code the module cannot see, under the lenient diagnostic policy
    /// ([`super::super::helpers::w210_unseen`]).
    pub unseen: UnseenView<'a>,
    /// The function has a procedure behind it (a `proc`, method or lambda).
    pub in_procedure: bool,
    /// Which arguments of a call `head` makes with that many words the
    /// procedure of the module it names never looks at; the flag says a `proc`
    /// is known to have taken the name over there.
    pub unread_arguments: UnreadArguments<'a>,
    /// Whole-module mutations that can invalidate a result-dependent write.
    pub command_mutations: Option<&'a crate::command_binding::ModuleCommandMutations>,
    /// The paths of the function, for a variable that exists with another.
    pub joint_paths: std::cell::OnceCell<super::JointPaths>,
    /// The statements that run a body in this frame, collected at the first
    /// read that asks.
    pub running_bodies: std::cell::OnceCell<Vec<super::body_writes::RunningBodies>>,
}

/// One read put to the verdict.
pub(in crate::analyser::diagnostics) struct Read<'r> {
    pub name: &'r str,
    /// The SSA version the read reaches.
    pub version: Version,
    pub block: BlockId,
    pub block_name: &'r str,
    /// The statement's index in the block; -1 for the block's terminator.
    pub index: i32,
    /// The statement the read sits in; `None` for a terminator read.
    pub statement: Option<&'r Statement>,
    pub terminator: Option<&'r Terminator>,
    /// The span of the statement or terminator, absolute.
    pub span: tcl_lexer::Span,
    pub class: UseClass,
    /// The def-use chain that recorded the read; `None` for a `return`
    /// value, which the chains do not record.
    pub chain: Option<&'r DefUseChain>,
}

/// The verdict on one read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::analyser::diagnostics) enum Verdict {
    /// The read finds the variable, or nothing shows it may not.
    Silent,
    /// The read may find the variable absent (W210): `Unbound` on every
    /// path, `MayBound` on some.
    ReadBeforeSet(Existence),
    /// A destroying read (`unset` without `-nocomplain`) of a place that may
    /// not exist (W213).
    Destroys(Existence),
}

/// The per-function state the verdict fills as it goes.
pub(in crate::analyser::diagnostics) struct ReadState<'a> {
    pub(super) links: same_frame_links::ReadFacts,
    array_defaults: ArrayDefaults<'a>,
    memo: PhiUndefMemo,
    names: FxHashMap<(String, Version, Version, bool), Option<NameFacts>>,
    /// What the replayed scripts leave.
    pub(super) replayed: Replayed,
    /// The reads of the function in order, read at the first that would warn.
    settled: std::cell::OnceCell<Option<SettledReads>>,
}

impl ReadState<'_> {
    /// The function's reads in order, where its text is at hand.
    pub(super) fn settled(
        &self,
        analyser: &Analyser,
        fu: &FunctionUnit,
        frame: &ReadFrame<'_>,
    ) -> Option<&SettledReads> {
        let read = || SettledReads::of(analyser, fu, frame, analyser.text_of(fu, frame)?);
        self.settled.get_or_init(read).as_ref()
    }
}

/// The facts of one name, by the version a read names and the one it reaches
/// ([`version_read_in`]), that the verdict reads at each of its reads; `None` in [`ReadState::names`] where no read of it can report.
#[derive(Clone, Copy)]
struct NameFacts {
    startup: StartupReadFacts,
    kill: Option<Kill>,
    gate: Gate,
}

/// Why the version is known undefined, beyond reaching an undef origin.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kill {
    /// An `unset` killed it.
    Unset,
    /// It is an element of an array no write made and no `array default`
    /// fills (whether or not an `unset` killed it too).
    Element,
}

/// Which fact alone may report a read of the version.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Gate {
    /// The existence rung at the read's place.
    Place,
    /// Only a same-frame link fact.
    Link,
    /// Only the rung's fact for the literal element, at a read no
    /// whole-array or computed write may serve.
    Element,
}

/// Registry-owned startup lifecycle facts for one SSA variable version.
#[derive(Clone, Copy)]
pub(super) struct StartupReadFacts {
    pub(super) readable: bool,
    initially_bound: bool,
    lazy_read: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum OrderedEntry {
    Invocation,
    BeforePrelude,
    SelectedScript,
}

/// What an earlier selected script in the block leaves of a place.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EarlierScript {
    /// The place is as it was.
    Keeps,
    /// The place is bound, if the script ran.
    Binds,
    /// The script may have unbound it.
    Unbinds,
    /// The statement runs no script a replay covers.
    NoScript,
    /// No replay of the statement says.
    Unknown,
}

/// Which arguments of a call the callee never looks at.
pub(crate) type UnreadArguments<'a> = &'a dyn Fn(&str, usize, bool) -> Option<Vec<bool>>;

/// The [`EarlierScript`] a statement of the block, by its index, leaves of a
/// place.
pub(super) type EarlierScripts<'a> = &'a dyn Fn(usize, &str) -> EarlierScript;

impl Analyser {
    /// The caller's place fact before one invocation's eager words run.
    /// A name used only by a projected script may have no SSA symbol.
    pub(super) fn script_entry_existence(
        &self,
        fu: &FunctionUnit,
        frame: &ReadFrame<'_>,
        block: BlockId,
        index: i32,
        name: &str,
    ) -> Existence {
        if frame.params.contains(name)
            || frame.extra_known_defined.contains(name)
            || self.startup_read_facts(frame, name, 0, false).readable
        {
            return Existence::Bound(BindingKind::Either);
        }
        // An element may be any of an array the frame did not make.
        let array = crate::naming::split_element_ref(name).map(|(array, _)| array);
        if name.contains("::")
            || frame.scope_aliases.contains(name)
            || array.is_some_and(|array| {
                frame.scope_aliases.contains(array)
                    || frame.params.contains(array)
                    || frame.extra_known_defined.contains(array)
            })
            || frame.supp.suppresses(name)
            || set_by_dictionary(fu, frame, block, index, name)
            || frame.unseen.ran_before_must(&fu.ssa, block, index)
            || frame.unseen.callee_may_write_before(&fu.ssa, block, index)
        {
            return Existence::Pending;
        }
        if let Some(fact) = root_twin_existence(fu, frame, block, index, name) {
            return fact;
        }
        match place_fact_at(fu, block, index, name) {
            FactView::Domain(DomainFact::Existence(fact)) => fact,
            FactView::Pending if fu.ssa.var_symbol(name).is_none() => Existence::Unbound,
            _ => Existence::Pending,
        }
    }

    /// Reconcile the sparse entry fact with the reaching binding before
    /// replaying the invocation's own effects. Only a selected caller
    /// script needs to recover facts for places missing from the host's uses.
    pub(super) fn ordered_entry_existence(
        &self,
        fu: &FunctionUnit,
        frame: &ReadFrame<'_>,
        block: BlockId,
        index: i32,
        name: &str,
        (entry, earlier): (OrderedEntry, EarlierScripts<'_>),
    ) -> Existence {
        let fact = self.script_entry_existence(fu, frame, block, index, name);
        if entry == OrderedEntry::Invocation && fact != Existence::MayBound {
            return fact;
        }
        if entry == OrderedEntry::SelectedScript
            && fact == Existence::Pending
            && self.unbound_since_its_twin(fu, frame, (block, index), name, earlier)
        {
            return Existence::MayBound;
        }
        let (Some(symbol), Some(body)) = (fu.ssa.var_symbol(name), fu.ssa.blocks.get(&block))
        else {
            return fact;
        };
        // A negative index is the block's terminator.
        let index = usize::try_from(index).unwrap_or(body.statements.len());
        let defining = body.statements[..index]
            .iter()
            .enumerate()
            .rev()
            .filter_map(|(at, statement)| statement.defs.get(&symbol).map(|version| (at, *version)))
            .find(|&(_, version)| !frame.supp.is_made_elsewhere(name, version));
        let version = defining
            .map(|(_, version)| version)
            .or_else(|| body.entry_versions.get(&symbol).copied())
            .unwrap_or_default();
        let binding = frame.supp.made_here(&fu.ssa, name, version);
        let key = (name.to_owned(), binding);
        let Some(registry) = self.registry.as_deref() else {
            return fact;
        };
        let can_undef = frame
            .supp
            .can_undef
            .contains(&(name.to_owned(), version_read_in(fu, name, binding, block)));
        let projected = match fact {
            Existence::MayBound
                if binding != 0
                    && !can_undef
                    && !frame.supp.killed.contains(&key)
                    && (!frame.supp.may_defs.contains_key(&key)
                        || frame.supp.binding_arms.contains(&key))
                    && (entry == OrderedEntry::SelectedScript
                        || defining.is_none_or(|(at, _)| {
                            let statement = &body.statements[at].statement;
                            // A statement before this one, not a bracket in its words.
                            let earlier = statement.synthetic_marker().is_none()
                                || crate::ssa::word_effects_host(&body.statements, at)
                                    .is_some_and(|host| host < index);
                            earlier || !truthy_output_writer(statement, registry)
                        })) =>
            {
                Existence::Bound(BindingKind::Either)
            }
            Existence::Pending if frame.supp.killed.contains(&key) => Existence::Unbound,
            Existence::Pending
                if (version == 0 || (entry == OrderedEntry::BeforePrelude && can_undef))
                    && !name.contains("::")
                    && !frame.scope_aliases.contains(name)
                    && !frame.supp.suppresses(name)
                    && (entry == OrderedEntry::SelectedScript
                        || !frame.unseen.callee_may_write_before(
                            &fu.ssa,
                            block,
                            i32::try_from(index).expect("projection index"),
                        ))
                    && !frame.unseen.ran_before_must(
                        &fu.ssa,
                        block,
                        i32::try_from(index).expect("projection index"),
                    ) =>
            {
                fu.sccp
                    .existence_at(block, (symbol, version))
                    .unwrap_or(fact)
            }
            _ => fact,
        };
        // A definition point already states what the words of its host do.
        let start = defining.map_or(0, |(at, _)| {
            crate::ssa::word_effects_host(&body.statements, at).unwrap_or(at) + 1
        });
        let mut clobbers = (start..index).rev().filter(|&at| {
            crate::sccp::may_clobber_existence(
                &body.statements[at].statement,
                (&fu.ssa, &fu.cfg),
                registry,
                self.lexer_config(),
                (name, projected),
            )
        });
        if projected != fact && entry == OrderedEntry::SelectedScript {
            // No statement since the place's last binding names it, so only
            // what an earlier script's replay shows of it is evidence.
            return after_earlier_scripts(clobbers.map(|at| earlier(at, name)), projected, fact);
        }
        match fact {
            // Every path binds it. Code since then that may do anything is no
            // evidence that it unset the name.
            Existence::MayBound if projected != fact => Existence::Pending,
            _ if projected != fact && clobbers.next().is_none() => projected,
            _ => fact,
        }
    }

    /// Whether an earlier script of the block unset `name`, which the root
    /// frame's `::name` had bound, with no write of either spelling since.
    fn unbound_since_its_twin(
        &self,
        fu: &FunctionUnit,
        frame: &ReadFrame<'_>,
        (block, index): (BlockId, i32),
        name: &str,
        earlier: EarlierScripts<'_>,
    ) -> bool {
        let (Some(registry), Some(body), Ok(index)) = (
            self.registry.as_deref(),
            fu.ssa.blocks.get(&block),
            usize::try_from(index),
        ) else {
            return false;
        };
        if frame.scope_aliases.contains(name) || frame.supp.suppresses(name) {
            return false;
        }
        let place = crate::naming::root_variable_spelling(name);
        let array = crate::naming::split_element_ref(place).map(|(array, _)| array);
        for at in (0..index).rev() {
            match earlier(at, name) {
                EarlierScript::Unbinds => return fu.cfg.in_root_frame(),
                EarlierScript::Binds => return false,
                EarlierScript::Keeps => continue,
                EarlierScript::NoScript | EarlierScript::Unknown => {}
            }
            let statement = &body.statements[at];
            let written = statement.defs.keys().any(|&symbol| {
                let written = crate::naming::root_variable_spelling(fu.ssa.var_name(symbol));
                written == place || Some(written) == array
            });
            if written
                || crate::sccp::may_clobber_existence(
                    &statement.statement,
                    (&fu.ssa, &fu.cfg),
                    registry,
                    self.lexer_config(),
                    (place, Existence::Bound(BindingKind::Either)),
                )
            {
                return false;
            }
        }
        false
    }

    /// Where the code of `fu` stands in the document: all of it, or the body of
    /// a procedure.
    fn text_of(&self, fu: &FunctionUnit, frame: &ReadFrame<'_>) -> Option<Span> {
        if frame.initial_global {
            return Some(Span::new(0, u32::try_from(self.source.len()).ok()?));
        }
        let body = self.result.all_procs.get(&fu.name)?.body_span;
        let blocks = fu.cfg.blocks.values();
        let mut statements = blocks.flat_map(|block| &block.statements);
        let first = statements.find(|statement| !statement.span().is_empty())?;
        let first = fu.abs_span(first.span());
        let inside = body.start() <= first.start() && first.end() <= body.end();
        inside.then(|| self.script_of(body))
    }

    /// The per-function state for [`Self::read_verdict`].
    pub(in crate::analyser::diagnostics) fn read_state<'a>(
        &self,
        fu: &'a FunctionUnit,
        frame: &ReadFrame<'_>,
    ) -> ReadState<'a> {
        let links = if frame.in_procedure && !frame.initial_global {
            same_frame_links::ReadFacts::build(
                fu,
                self.registry.as_deref(),
                frame,
                &self.head_identities,
            )
        } else {
            same_frame_links::ReadFacts::default()
        };
        ReadState {
            links,
            array_defaults: ArrayDefaults::new(fu, self.registry.clone()),
            memo: PhiUndefMemo::default(),
            names: FxHashMap::default(),
            replayed: Replayed::default(),
            settled: std::cell::OnceCell::new(),
        }
    }

    /// The W210 read verdict: whether `read` may find its variable absent.
    ///
    /// In order: code that writes a name it computes may define any name read
    /// after it, unless every path between them unsets the name; the read's
    /// version must reach an undef origin, and the name must not be bound by
    /// its frame ([`Self::read_name_facts`]); the path to the read must not
    /// write it ([`Self::read_path_writes`]); the statement must really read
    /// it, outside a guard that proves it bound
    /// ([`Self::read_point_tolerates`]); a destroying read is W213's; a
    /// self-initialising one and a startup binding read nothing absent; and
    /// the existence rung has the last word.
    pub(in crate::analyser::diagnostics) fn read_verdict(
        &self,
        fu: &FunctionUnit,
        frame: &ReadFrame<'_>,
        state: &mut ReadState<'_>,
        read: &Read<'_>,
    ) -> Verdict {
        let code = crate::unseen_effects::FunctionCode {
            cfg: &fu.cfg,
            ssa: &fu.ssa,
            registry: self.verdict_registry(),
            executable: frame.considered,
        };
        let at = (read.block, read.index);
        let unset = || state.replayed.unset_since_data(frame.unseen, at, read.name);
        if read.class == UseClass::Quoted
            || (frame.unseen.may_supply_by_name(read.name, at, &code) && !unset())
        {
            return Verdict::Silent;
        }
        if self.rebound_name_read(fu, read)
            || self.only_in_unread_arguments(frame, read)
            || self.only_where_a_procedure_has_it(read.span, read.name, frame.in_procedure)
            || self.only_where_a_handler_binds_it(read)
        {
            return Verdict::Silent;
        }
        let Some(facts) = self.read_name_facts(fu, frame, state, read) else {
            return Verdict::Silent;
        };
        if self.read_path_writes(fu, frame, facts, read) {
            return Verdict::Silent;
        }
        let linked = state.links.at(read.block_name, read.index, read.name);
        let fact = || {
            linked.map_or_else(
                || reportable(&place_fact(fu, read)),
                |fact| reportable(&FactView::Domain(DomainFact::Existence(fact))),
            )
        };
        if facts.gate == Gate::Link && linked != Some(Existence::Unbound) {
            return Verdict::Silent;
        }
        if facts.gate == Gate::Element
            && (may_define_at(fu, read.block, read.index, read.name)
                || self.substitutes_a_command(read.span)
                || fact() != Some(Existence::Unbound))
        {
            return Verdict::Silent;
        }
        if (facts.kill == Some(Kill::Element) || facts.gate == Gate::Element)
            && reads_only_array_base(
                read.statement,
                read.name,
                may_define_at(fu, read.block, read.index, read.name),
                self.registry.as_deref(),
                self.lexer_config(),
            )
        {
            return Verdict::Silent;
        }
        let set_before_read = || {
            !substituted_before_it_is_set(
                read.statement,
                read.name,
                self.registry.as_deref(),
                self.lexer_config(),
            )
        };
        // Ahead of the reasons below, which walk the statement's words.
        if (embedded_cell_update_read(read.statement, read.name) && set_before_read())
            || self.read_point_tolerates(fu, read, fact)
        {
            return Verdict::Silent;
        }
        if let Some(Statement::Call { command, args, .. }) = read.statement
            && super::destroys_variable(self.registry.as_deref(), command)
        {
            return destroy_verdict(args, facts, read, fact());
        }
        if facts.startup.readable
            || (use_site_safe_initialises(read.statement, read.name) && set_before_read())
        {
            return Verdict::Silent;
        }
        match fact() {
            Some(fact)
                if facts.kill == Some(Kill::Unset)
                    || !computed_command_may_have_bound(
                        fu,
                        (read.block, read.index),
                        read.name,
                    ) && !super::joint_existence::exists_beside_a_guarded_name(
                        fu, frame, read, &code,
                    ) =>
            {
                // Last, as it analyses the definitions.
                if self.only_where_a_definition_binds_it(read) {
                    Verdict::Silent
                } else {
                    Verdict::ReadBeforeSet(fact)
                }
            }
            _ => Verdict::Silent,
        }
    }

    /// Whether the statement mentions the name only in braced words of a call
    /// to a procedure of the module that never looks at them (#3106). A braced
    /// word is otherwise taken for a script the callee may run in this frame.
    fn only_in_unread_arguments(&self, frame: &ReadFrame<'_>, read: &Read<'_>) -> bool {
        let Some(
            statement @ Statement::Call {
                command,
                args,
                tokens: Some(tokens),
                ..
            },
        ) = read.statement
        else {
            return false;
        };
        let Some(registry) = self.registry.as_deref() else {
            return false;
        };
        let taken_over = matches!(
            self.head_identities.verdict_at(command, read.span.start()),
            HeadVerdict::Rebound { .. }
        );
        if read.class != UseClass::Substituted
            || !(0..args.len()).any(|index| tokens.arg_is_braced_literal(index))
            || (registry.get(command).is_some() && !taken_over)
        {
            return false;
        }
        let head = statement.canonical_command_or_source();
        let Some(unread) = (frame.unread_arguments)(head, args.len(), taken_over) else {
            return false;
        };
        let mut scanner = VarReferenceScanner::with_config(
            VarScanOptions {
                include_var_read_roles: true,
                element_qualified: true,
                ..Default::default()
            },
            self.lexer_config(),
        );
        let mut mentions = |text: &str| scanner.scan_word(text, registry).contains(read.name);
        !mentions(command)
            && args
                .iter()
                .zip(unread)
                .enumerate()
                .all(|(index, (arg, unread))| {
                    (unread && tokens.arg_is_braced_literal(index)) || !mentions(arg)
                })
    }

    /// Whether the statement, a `try` of a script it computes, mentions the
    /// name only in the bodies of the handlers that bind it.
    fn only_where_a_handler_binds_it(&self, read: &Read<'_>) -> bool {
        let Some(Statement::Barrier {
            command,
            args,
            tokens: Some(tokens),
            ..
        }) = read.statement
        else {
            return false;
        };
        let registry = self.verdict_registry();
        let texts: Vec<&str> = args.iter().map(String::as_str).collect();
        let Some(invocation) =
            registry.try_control_invocation(command, &texts, registry.own_surface_query())
        else {
            return false;
        };
        let (mut bound, mut bodies) = (false, Vec::new());
        for clause in &invocation.clauses {
            bound |= clause.variable_names.iter().any(|name| name == read.name);
            if !clause.fallthrough {
                if bound && tokens.arg_is_braced_literal(clause.body_index) {
                    bodies.push(clause.body_index);
                }
                bound = false;
            }
        }
        let mut scanner = VarReferenceScanner::with_config(
            VarScanOptions {
                include_var_read_roles: true,
                element_qualified: true,
                ..Default::default()
            },
            self.lexer_config(),
        );
        !bodies.is_empty()
            && !args.iter().enumerate().any(|(index, arg)| {
                !bodies.contains(&index) && scanner.scan_word(arg, registry).contains(read.name)
            })
    }

    /// The registry's by-name role belongs to the command the head reaches.
    /// A substitution in the written argv still runs when the head is rebound.
    fn rebound_name_read(&self, fu: &FunctionUnit, read: &Read<'_>) -> bool {
        if read.class != UseClass::Name {
            return false;
        }
        let Some(statement) = read.statement else {
            return false;
        };
        if fu.cfg.rebound_command_bindings.contains(&statement.span()) {
            return true;
        }
        let Statement::Call { command, .. } = statement else {
            return false;
        };
        if self
            .head_identities
            .verdict_at(command, read.span.start())
            .trusted()
            || super::destroys_variable(self.registry.as_deref(), command)
        {
            return false;
        }
        // A named read from an eager nested command shares this SSA site.
        // Keep it when the invocation includes code the direct role cannot
        // account for.
        !self.substitutes_a_command(read.span)
    }

    /// The facts of the read's `(name, version)`, or `None` where its
    /// version reaches no undef origin or its frame binds the name: a
    /// parameter, a scope alias, a qualified name, a name bound at entry, a
    /// `dict with` key or alias tail, an element of an array something may
    /// fill. An `unset` of the version, and a same-frame link fact, override
    /// the conservative ones.
    fn read_name_facts(
        &self,
        fu: &FunctionUnit,
        frame: &ReadFrame<'_>,
        state: &mut ReadState<'_>,
        read: &Read<'_>,
    ) -> Option<NameFacts> {
        let reached = version_read_in(fu, read.name, read.version, read.block);
        let failed = &frame.supp.failed_catches;
        let reached = failed.version_read_in(fu, read.name, reached, read.block);
        let key = (
            read.name.to_owned(),
            read.version,
            reached,
            read.chain.is_some(),
        );
        if let Some(facts) = state.names.get(&key) {
            return *facts;
        }
        let facts = self.compute_name_facts(fu, frame, state, read, reached);
        state.names.insert(key, facts);
        facts
    }

    fn compute_name_facts(
        &self,
        fu: &FunctionUnit,
        frame: &ReadFrame<'_>,
        state: &mut ReadState<'_>,
        read: &Read<'_>,
        reached: Version,
    ) -> Option<NameFacts> {
        let (name, version) = (read.name, read.version);
        let key = (name.to_owned(), version);
        let supp = frame.supp;
        let killed_element = unbound_element_base(fu, name, version)
            .is_some_and(|base| state.array_defaults.none_for(base));
        let explicit_kill = supp.killed.contains(&key);
        let killed = explicit_kill || killed_element;
        let undef = match read.chain {
            Some(chain) => {
                chain.definition.kind == DefKind::Parameter
                    || killed
                    || supp.can_undef.contains(&(name.to_owned(), reached))
            }
            None => self.return_version_can_undef(fu, frame, &mut state.memo, name, reached),
        };
        let link_read = state.links.tracks(name);
        if (!undef || frame.params.contains(name)) && !link_read {
            return None;
        }
        let startup = self.startup_read_facts(frame, name, version, explicit_kill);
        if startup.lazy_read && explicit_kill {
            return None;
        }
        let element_point = !link_read
            && !killed_element
            && array_base_may_be_defined(fu, name, frame, explicit_kill);
        let scope_alias = frame.scope_aliases.contains(name) && !killed;
        if (element_point && !state.array_defaults.literal_element(name))
            || (name.contains("::") && !killed)
            || (scope_alias && !link_read)
            || frame.extra_known_defined.contains(name)
            || supp.suppresses_read(&key)
        {
            return None;
        }
        let kill = if killed_element {
            Some(Kill::Element)
        } else {
            explicit_kill.then_some(Kill::Unset)
        };
        let gate = if !undef || scope_alias {
            Gate::Link
        } else if element_point {
            Gate::Element
        } else {
            Gate::Place
        };
        Some(NameFacts {
            startup,
            kill,
            gate,
        })
    }

    /// Whether a `return` read of `version` may find `name` undefined: its
    /// binding is not the entry one (the chains hold those reads) and it
    /// reaches an undef origin through the phis ([`phi_can_undef`]).
    fn return_version_can_undef(
        &self,
        fu: &FunctionUnit,
        frame: &ReadFrame<'_>,
        memo: &mut PhiUndefMemo,
        name: &str,
        version: Version,
    ) -> bool {
        let binding = fu
            .ssa
            .var_symbol(name)
            .map_or(version, |symbol| fu.ssa.binding_version(symbol, version));
        if binding == 0 {
            return false;
        }
        let context = self.analysis_context();
        let ctx = PhiUndefCtx {
            registry: self.verdict_registry(),
            phi_def: &frame.supp.phi_def,
            phi_block: &frame.supp.phi_block,
            killed: &frame.supp.killed,
            may_defs: &frame.supp.may_defs,
            considered: frame.considered,
            executable_edges: &fu.sccp.executable_edges,
            possible_jumps: &fu.cfg.possible_jumps,
            sccp: &fu.sccp,
            initial_global: frame.initial_global,
            global_aliases: frame.global_aliases,
            dialect: Some(context.context().authoring_query()),
            ssa: &fu.ssa,
            finally_exits: &fu.cfg.finally_exits,
            preserved: &fu.sccp.preserved,
            unseen: frame.unseen,
        };
        phi_can_undef(name, version, &ctx, memo)
    }

    fn verdict_registry(&self) -> &tcl_registry::CommandRegistry {
        self.registry
            .as_deref()
            .unwrap_or_else(|| tcl_registry::default_registry())
    }

    /// Tcl 8.x's registry-declared `tcl_precision` read trace recreates its
    /// value after `unset`; an eager startup binding (`argv`) does not. Both
    /// apply only to the initial global frame's version zero, a qualified
    /// global, or a registry-declared global alias, never a local shadow.
    pub(super) fn startup_read_facts(
        &self,
        frame: &ReadFrame<'_>,
        name: &str,
        version: Version,
        killed: bool,
    ) -> StartupReadFacts {
        use super::super::helpers::{has_global_startup_binding, startup_var_name};
        let registry = self.verdict_registry();
        let context = self.analysis_context();
        let dialect = Some(context.context().authoring_query());
        let global = has_global_startup_binding(name, frame.initial_global, frame.global_aliases);
        let startup_name = startup_var_name(name);
        StartupReadFacts {
            readable: global
                && version == 0
                && !killed
                && registry.is_readable_at_startup(startup_name, dialect),
            initially_bound: global
                && version == 0
                && registry.is_initially_bound(startup_name, dialect),
            lazy_read: global && registry.is_lazily_readable(startup_name, dialect),
        }
    }

    /// Whether the statement tolerates the name's absence, or does not read
    /// it at all: a body-local write in an opaque script, a synthesised
    /// effect statement, the existence query's own word, an absent-tolerant
    /// argument, an `expr` guard, a script handed to a computed command with
    /// the name it binds (#3513), or the region of an `info exists` guard —
    /// unless the rung holds the place unbound there after the guard's test
    /// found it possibly bound, as after an `unset` in the guarded body
    /// (#2371).
    fn read_point_tolerates(
        &self,
        fu: &FunctionUnit,
        read: &Read<'_>,
        fact: impl Fn() -> Option<Existence>,
    ) -> bool {
        let registry = self.registry.as_deref();
        let config = self.lexer_config();
        barrier_body_locally_sets(
            read.statement,
            read.name,
            registry,
            config,
            (&self.head_identities, read.span.start()),
        ) || read.statement.is_some_and(statement_is_synthetic_effect)
            || is_existence_query_word(read.statement, read.name, registry, config)
            || self.tolerates_absent_read(read.statement, read.terminator, read.name, read.span)
            || self.expression_guards_use(read.statement, read.terminator, read.name, read.span)
            || computed_command_is_given_the_name(read.statement, read.name, registry, config)
            || (fu.sccp.guarded(&fu.ssa, read.name, read.block)
                && (fact() != Some(Existence::Unbound)
                    || !guard_tested_possibly_bound(fu, read.name, read.block)))
    }
}

impl Analyser {
    /// Whether the path to the read writes the name where SSA does not see
    /// it: a route the solver proved never runs past a preserved
    /// definition, a loop that may run and assigns it on every pass, an
    /// `expr` substitution or a `dict with` key ahead of the read, or, for
    /// the entry version, code the module cannot see that runs first on
    /// every path.
    fn read_path_writes(
        &self,
        fu: &FunctionUnit,
        frame: &ReadFrame<'_>,
        facts: NameFacts,
        read: &Read<'_>,
    ) -> bool {
        let supp = frame.supp;
        let key = (read.name.to_owned(), read.version);
        (supp.preserved_undef.contains(&key) && !fu.sccp.executable_blocks.contains(&read.block))
            || supp.after_loop_defined(&key, read.block_name)
            || supp.written_by_substitution_before(read.name, &fu.ssa, read.block, read.index)
            || self.registry.as_deref().is_some_and(|registry| {
                Guards::new(self, registry, frame).error_was_caught(read.name, read.span)
            })
            || (facts.kill.is_none()
                && supp.written_by_dictionary_before(read.name, &fu.ssa, read.block, read.index)
                && !supp.unset_since_dictionary(
                    fu,
                    (read.block, read.index),
                    (read.name, read.version),
                ))
            || (facts.kill.is_none()
                && self.registry.as_deref().is_some_and(|registry| {
                    Guards::new(self, registry, frame).caught_link_may_set(
                        fu,
                        (read.block, read.index),
                        read.name,
                    )
                }))
            || (supp.links_to(read.name)
                && self.registry.as_deref().is_none_or(|registry| {
                    Guards::new(self, registry, frame).link_may_set(
                        fu,
                        (read.block, read.index),
                        read.name,
                    )
                }))
            || self.registry.as_deref().is_some_and(|registry| {
                self.body_sets(
                    fu,
                    (read.name, read.version),
                    (read.block, read.index),
                    (frame, registry),
                )
            })
            || (unseen_may_supply_entry(fu, frame, facts, read)
                && (frame
                    .unseen
                    .ran_before_must(&fu.ssa, read.block, read.index)
                    || frame
                        .unseen
                        .callee_may_write_before(&fu.ssa, read.block, read.index)
                    || self.registry.as_deref().is_some_and(|registry| {
                        Guards::new(self, registry, frame).script_elsewhere_may_set(
                            fu,
                            (read.block, read.index),
                            read.name,
                        )
                    })))
    }
}

/// Code that runs after a merge can supply its missing entry binding. A
/// local unbind or opaque definition is still a possible missing origin.
fn unseen_may_supply_entry(
    fu: &FunctionUnit,
    frame: &ReadFrame<'_>,
    facts: NameFacts,
    read: &Read<'_>,
) -> bool {
    if read.version == 0 {
        return true;
    }
    if facts.kill.is_some() {
        return false;
    }
    let supp = frame.supp;
    let origin = supp.made_here(&fu.ssa, read.name, read.version);
    if origin == 0 {
        return true;
    }
    let key = (read.name.to_owned(), origin);
    let Some(phi) = supp.phi_def.get(&key) else {
        return false;
    };
    phi.incoming.values().all(|version| {
        let version = supp.made_here(&fu.ssa, read.name, *version);
        let incoming = (read.name.to_owned(), version);
        !supp.killed.contains(&incoming)
            && !supp.may_defs.contains_key(&incoming)
            && !supp.phi_def.contains_key(&incoming)
    })
}

/// W213's verdict on a destroying read: definite on an unbound place, "may
/// not exist" on a may-bound one. `-nocomplain` raises nothing, an eager
/// startup binding exists at its first `unset`, and a lazy one does once an
/// earlier read in the block has materialised it.
fn destroy_verdict(
    args: &[String],
    facts: NameFacts,
    read: &Read<'_>,
    fact: Option<Existence>,
) -> Verdict {
    // registry-axis-ok: options — the unbind's quiet form, as `UnbindSemantics` reads it; until an option descriptor states which form raises on an absent target
    if args.iter().any(|arg| arg == "-nocomplain") {
        return Verdict::Silent;
    }
    let materialised = facts.startup.lazy_read
        && read.chain.is_some_and(|chain| {
            chain.uses.iter().any(|prior| {
                prior.block == read.block_name
                    && prior.statement_index >= 0
                    && prior.statement_index < read.index
                    && prior.class != UseClass::Quoted
            })
        });
    match fact {
        Some(fact) if !facts.startup.initially_bound && !materialised => Verdict::Destroys(fact),
        _ => Verdict::Silent,
    }
}

/// The existence fact the read finds at its place: before its statement, or
/// at the block's exit for a terminator read
/// ([`crate::compilation_unit::FunctionUnit::existence`]).
fn place_fact(fu: &FunctionUnit, read: &Read<'_>) -> FactView {
    place_fact_at(fu, read.block, read.index, read.name)
}

fn truthy_output_writer(statement: &Statement, registry: &tcl_registry::CommandRegistry) -> bool {
    let Statement::Call { args, .. } = statement else {
        return false;
    };
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    registry
        .resolve_invocation(
            statement.canonical_command_or_source(),
            &args,
            registry.own_surface_query(),
        )
        .is_some_and(|call| {
            call.semantics.value.semantics().is_some_and(
                tcl_registry::value_transfer::CommandSemantics::truthy_result_writes_outputs,
            )
        })
}

fn place_fact_at(fu: &FunctionUnit, block: BlockId, index: i32, name: &str) -> FactView {
    let Some(symbol) = fu.ssa.var_symbol(name) else {
        return FactView::Pending;
    };
    let point = match usize::try_from(index) {
        Ok(index) => ExistencePoint::Before(block, index),
        Err(_) => ExistencePoint::Exit(block),
    };
    fu.existence(symbol, point)
}

/// The version of a place before `index` of `block`; a negative index is the
/// block's terminator.
fn version_before(
    fu: &FunctionUnit,
    block: BlockId,
    index: i32,
    symbol: crate::ssa::Symbol,
) -> Option<Version> {
    let body = fu.ssa.blocks.get(&block)?;
    let before = usize::try_from(index).unwrap_or(body.statements.len());
    let written = body.statements[..before]
        .iter()
        .rev()
        .find_map(|statement| statement.defs.get(&symbol));
    let version = written.or_else(|| body.entry_versions.get(&symbol));
    Some(version.copied().unwrap_or_default())
}

/// Whether a `dict with` ahead of `index` may have set `name`, with no
/// `unset` of it as the last thing that names it.
fn set_by_dictionary(
    fu: &FunctionUnit,
    frame: &ReadFrame<'_>,
    block: BlockId,
    index: i32,
    name: &str,
) -> bool {
    let supp = frame.supp;
    let unset = || {
        let symbol = fu.ssa.var_symbol(name)?;
        let version = version_before(fu, block, index, symbol)?;
        let made = supp.made_here(&fu.ssa, name, version);
        Some(
            supp.killed.contains(&(name.to_owned(), made))
                || supp.unset_since_dictionary(fu, (block, index), (name, version)),
        )
    };
    supp.written_by_dictionary_before(name, &fu.ssa, block, index) && !unset().unwrap_or(false)
}

/// What the root frame's `::name` says of `name` before `index` of `block`:
/// `None` when nothing there has written, unset or tested it.
fn root_twin_existence(
    fu: &FunctionUnit,
    frame: &ReadFrame<'_>,
    block: BlockId,
    index: i32,
    name: &str,
) -> Option<Existence> {
    if !fu.cfg.in_root_frame() {
        return None;
    }
    let base = crate::naming::split_element_ref(name).map(|(base, _)| base);
    let mut found = None;
    for name in [Some(name), base].into_iter().flatten() {
        let Some(twin) = crate::cell_reads::root_twin(name) else {
            continue;
        };
        let Some(symbol) = fu.ssa.var_symbol(&twin) else {
            continue;
        };
        let version = version_before(fu, block, index, symbol)?;
        let binding = frame.supp.made_here(&fu.ssa, &twin, version);
        let key = (twin, binding);
        // A merge some path reaches without a write says no more than none.
        let written = binding != 0
            && (frame.supp.killed.contains(&key) || !frame.supp.can_undef.contains(&key));
        if !written {
            if !fu.sccp.guard_tests(&fu.ssa, &key.0, block).is_empty() {
                return Some(Existence::Pending);
            }
            continue;
        }
        if !frame.supp.killed.contains(&key) {
            return Some(Existence::Pending);
        }
        found = Some(Existence::Unbound);
    }
    found
}

/// Whether one of the `info exists` tests guarding `block` found `name`
/// possibly bound ([`crate::sccp::SccpResult::guard_tests`]).
fn guard_tested_possibly_bound(fu: &FunctionUnit, name: &str, block: BlockId) -> bool {
    fu.sccp
        .guard_tests(&fu.ssa, name, block)
        .into_iter()
        .any(|test| reportable(&place_fact_at(fu, test, -1, name)) != Some(Existence::Unbound))
}

/// What a place holds after the `earlier` scripts, latest first: `projected`,
/// unless one of them leaves only the sparse `fact` as evidence.
fn after_earlier_scripts(
    earlier: impl Iterator<Item = EarlierScript>,
    projected: Existence,
    fact: Existence,
) -> Existence {
    let mut entered = projected;
    for script in earlier {
        match (script, fact) {
            (EarlierScript::Keeps, _) | (EarlierScript::NoScript, Existence::Pending) => {}
            (EarlierScript::Binds, Existence::MayBound) => break,
            (EarlierScript::Unknown | EarlierScript::NoScript, Existence::MayBound) => {
                entered = Existence::Pending;
            }
            _ => return fact,
        }
    }
    entered
}

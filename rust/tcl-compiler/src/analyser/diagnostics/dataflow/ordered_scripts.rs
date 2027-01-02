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

//! Source-mapped W210 reads in ordered words and registry-selected scripts.

use std::borrow::Cow;
use std::cell::RefCell;

use rustc_hash::{FxHashMap, FxHashSet};
use tcl_core_types::Code;
use tcl_dialect::EscapeSyntax;
use tcl_lexer::{SourceMap, Span, Token, TokenType, word_parts};
use tcl_registry::hooks::LoweringHookId;
use tcl_registry::registry::{ExactInvocationCompletion, InvocationCompletionKnowledge};
use tcl_registry::result_stability::ResultStability;
use tcl_registry::spec::OrderedCallerScripts;
use tcl_registry::value_transfer::{AnalysisTier, BindingKind, DomainFact, Existence, FactView};
use tcl_registry::{
    ArgRole, BodyKind, ClausePlan, ClauseTiming, CommandBindingTransition, CommandRegistry,
    InterpreterScope, IntrinsicId, InvocationArguments, InvocationWord, InvocationWords,
    ResolvedInvocation, ScriptTiming, SemanticOperationId, StateTransition, StateTransitions,
    Traits,
};

use super::ordered_guards::{Guards, ScriptWrites, divides_by_zero, spellings_in};
use super::ordered_links::{Links, may_follow, statement_links};
use super::read_verdict::{EarlierScript, OrderedEntry, ReadFrame, TraceEvidence};
use super::same_frame_links::ReadFacts;
use crate::analyser::bounds_checks::loop_termination_candidate;
use crate::analyser::state::Analyser;
use crate::cfg::{BlockId, Terminator};
use crate::compilation_unit::FunctionUnit;
use crate::depth_guard::MAX_BRACKET_TEXT_DEPTH;
use crate::expr_ast::{ExprNode, UnaryOp};
use crate::ir::{CommandTokens, Statement, WordExpr, WordPart};
use crate::naming::{bareword_resolution_candidates, is_dynamic_word, qualify};
use crate::packed_options::unpacked;
use crate::realm::HeadVerdict;
use crate::registry_invocation::effective_invocation_word;
use crate::segmenter::{SegmentedCommand, segment_commands_with_offset_and_config};
use crate::ssa::Version;
use crate::tcl_expr_eval::{
    ConditionReading, EdgeFacts, Env, EnvValue, PlaceFact, condition_edge_facts,
    eval_tcl_expr_with_policy,
};

/// `array unset`: may take elements from the array it names, and binds nothing.
pub(super) const ARRAY_REDUCTION: Traits =
    Traits::CONDITIONAL_VARIABLE_WRITE.union(Traits::FIRE_AND_FORGET_TEARDOWN);

/// The passes of a loop that is read pass by pass, and the most text of its
/// body and the most places that are followed through them.
const EACH_PASS: std::ops::RangeInclusive<usize> = 2..=8;
const MOST_PASS_TEXT: usize = 20_000;
const MOST_PASS_PLACES: usize = 4_000;
/// The longest function that is read in order for [`SettledReads`].
const MOST_SETTLED_TEXT: usize = 200_000;

/// What the first pass of the loop around a place may do.
#[derive(Clone, Default)]
struct FirstPass {
    /// What each loop variable holds.
    values: FxHashMap<String, String>,
    /// Whether it may come this way: what led here is a condition that no pass
    /// changes.
    steady: bool,
}

#[derive(Clone, Default)]
struct Facts {
    places: FxHashMap<String, Existence>,
    written: FxHashSet<String>,
    /// Names a command unbound and nothing has written since, whatever a
    /// variable trace may have done about it.
    unbound: FxHashSet<String>,
    /// Those of `places` that a procedure it called left unset.
    unset_by_call: FxHashSet<String>,
    /// Places that a command such as `scan` was given to write, on every path
    /// that leaves them unset: whether a later command of its script reads them.
    offered: FxHashMap<String, bool>,
    /// The literal each place was last given.
    values: FxHashMap<String, String>,
    pass: FirstPass,
    /// The arrays that hold no element but those in `places`.
    whole: FxHashSet<String>,
    opaque: bool,
    dispatch_uncertain: bool,
    /// Whether the first run of the script may not come this way.
    conditional: bool,
    /// The `-errorcode` of the error that stopped the script, where a path
    /// with these facts has stopped at one that is known.
    error_code: Option<String>,
    /// The variable links made so far.
    links: Links,
}

impl Facts {
    /// Whether no command left what the scripts did in doubt.
    fn is_certain(&self) -> bool {
        !self.opaque && !self.dispatch_uncertain
    }

    /// The spelling `name` is kept under.
    fn place<'n>(&self, name: &'n str) -> Cow<'n, str> {
        let own = self.links.spelling(name);
        self.links.place(own).map_or(Cow::Borrowed(own), Cow::Owned)
    }

    /// Records a link, or that its local may now hold anything.
    fn link(
        &mut self,
        alias: &tcl_registry::VariableCellAliasTransition,
        registry: &CommandRegistry,
    ) {
        let Some(local) = alias.local.literal() else {
            self.widen_places();
            return;
        };
        if !self.links.establish(alias, registry) {
            let local = self.links.spelling(local).to_owned();
            self.write_place(local, Existence::Pending);
        }
    }

    fn widen_places(&mut self) {
        self.places.clear();
        self.written.clear();
        self.unbound.clear();
        self.unset_by_call.clear();
        self.offered.clear();
        self.values.clear();
        self.pass.values.clear();
        self.whole.clear();
        self.opaque = true;
    }

    /// Whether a write to an element these facts cannot name may be to `name`.
    fn wrote_unknown_element(&self, name: &str) -> bool {
        crate::naming::split_element_ref(&self.place(name))
            .is_some_and(|(array, _)| self.places.get(array) == Some(&Existence::Pending))
    }

    fn unbind(&mut self, name: &str, fact: Existence) {
        self.write(name, fact);
        self.unbound
            .insert(globalless(&self.place(name)).to_owned());
    }

    /// Whether some path unset `name`, or the array it is an element of, and
    /// has not written that name since.
    fn unset_on_some_path(&self, name: &str) -> bool {
        let name = self.place(name);
        let array = crate::naming::split_element_ref(&name).map(|(array, _)| array);
        [Some(&*name), array]
            .into_iter()
            .flatten()
            .any(|name| self.unbound.contains(globalless(name)))
    }

    /// What these facts, once their script has completed, leave of `name` as
    /// it was before. A `guarded` script may not have run.
    fn leave(&self, name: &str, guarded: bool) -> EarlierScript {
        let name = &*self.place(name);
        let base = crate::naming::split_element_ref(name).map(|(base, _)| base);
        let place = |name: &str| {
            let mut places = self.places.iter();
            places.find_map(|(place, fact)| (globalless(place) == globalless(name)).then_some(fact))
        };
        let exact = place(name);
        let unbound = [Some(name), base.filter(|_| exact.is_none())]
            .into_iter()
            .flatten()
            .any(|name| self.unbound.contains(globalless(name)));
        // A script that wrote only elements it names leaves the others.
        let only_named = exact.is_none()
            && base.is_some_and(|array| {
                !self.written.iter().any(|name| {
                    globalless(name) == globalless(array)
                        || crate::naming::split_element_ref(name).is_some_and(|(of, element)| {
                            globalless(of) == globalless(array) && is_dynamic_word(element)
                        })
                })
            });
        let fact = exact.or_else(|| base.filter(|_| !only_named).and_then(place));
        match fact {
            _ if unbound && !guarded => EarlierScript::Unbinds,
            Some(Existence::Unbound | Existence::MayBound) if !guarded => EarlierScript::Unbinds,
            // A test its constraint may skip proves no binding.
            Some(Existence::Bound(_)) if guarded => EarlierScript::Keeps,
            Some(Existence::Bound(_)) => EarlierScript::Binds,
            None if !self.opaque && !self.dispatch_uncertain => EarlierScript::Keeps,
            _ => EarlierScript::Unknown,
        }
    }

    fn write(&mut self, name: &str, fact: Existence) {
        if self.links.reaches_unknown(name) {
            self.widen_places();
        }
        let place = self.place(name).into_owned();
        self.write_place(place, fact);
    }

    fn write_place(&mut self, name: String, fact: Existence) {
        use crate::naming::split_element_ref;
        if let Some((array, _)) = split_element_ref(&name) {
            if matches!(fact, Existence::Bound(_)) {
                self.places
                    .insert(array.to_owned(), Existence::Bound(BindingKind::Array));
            }
        } else {
            self.places.retain(|element, _| {
                split_element_ref(element).is_none_or(|(array, _)| array != name)
            });
            self.whole.remove(&name);
        }
        self.unbound.remove(globalless(&name));
        self.unset_by_call.remove(&name);
        self.offered.remove(&name);
        self.values.remove(&name);
        self.pass.values.remove(&name);
        self.written.insert(name.clone());
        self.places.insert(name, fact);
    }
}

/// Whether each of two paths that join has `name` bound or offered, one at
/// least offered, and if so whether a later command reads it.
fn offered_on_paths(name: &str, paths: [(&Facts, Existence); 2]) -> Option<bool> {
    let mut found = None;
    for (facts, fact) in paths {
        match (fact, facts.offered.get(name)) {
            (Existence::Bound(_), _) => {}
            (Existence::MayBound, Some(&later)) => {
                found = Some(later && found.unwrap_or(true));
            }
            _ => return None,
        }
    }
    found
}

#[derive(Default)]
struct Flow {
    normal: Option<Facts>,
    stopped: Vec<(Option<Code>, Facts)>,
}

impl Flow {
    fn continuing(facts: Facts) -> Self {
        Self {
            normal: Some(facts),
            ..Self::default()
        }
    }

    fn offered(&self) -> FxHashMap<String, bool> {
        (self.normal.as_ref()).map_or_else(FxHashMap::default, |facts| facts.offered.clone())
    }

    /// What comes next reads the places that were offered since `around`.
    fn read_later(&mut self, around: &FxHashMap<String, bool>) {
        for (name, later) in self.normal.iter_mut().flat_map(|facts| &mut facts.offered) {
            *later |= !around.contains_key(name);
        }
    }

    /// Only the words, or operands, since `around` read what was offered in
    /// them: a script of the command may run because it is unset.
    fn read_no_later(&mut self, around: &FxHashMap<String, bool>) {
        for (name, later) in self.normal.iter_mut().flat_map(|facts| &mut facts.offered) {
            *later &= around.get(name) == Some(&true);
        }
    }

    /// Whether the first run of the script may not come this way.
    fn is_conditional(&self) -> bool {
        self.normal.as_ref().is_some_and(|facts| facts.conditional)
    }

    fn set_conditional(&mut self, conditional: bool) {
        if let Some(facts) = self.normal.as_mut() {
            facts.conditional = conditional;
        }
    }

    /// Goes on where a condition holds, `steady` or not, from a place that the
    /// first run may not come to if `entered`.
    fn set_steady(&mut self, steady: bool, entered: bool) {
        if let Some(facts) = self.normal.as_mut() {
            facts.pass.steady = steady && (facts.pass.steady || !entered);
        }
    }

    /// What holds of one pass of a loop ends with it: `before` is what held
    /// before the loop.
    fn leave_loop(&mut self, before: Option<&Facts>) {
        let stopped = self.stopped.iter_mut().map(|(_, facts)| facts);
        for facts in self.normal.iter_mut().chain(stopped) {
            facts.pass.steady = before.is_some_and(|before| before.pass.steady);
            facts.pass.values.retain(|name, value| {
                before.is_some_and(|before| before.pass.values.get(name) == Some(value))
            });
        }
    }

    /// Whether a path leaves the script here.
    fn leaves(&self) -> bool {
        self.normal.is_none() || self.stopped.iter().any(|(code, _)| code.is_some())
    }

    fn dispatch_is_certain(&self) -> bool {
        self.normal
            .iter()
            .chain(self.stopped.iter().map(|(_, facts)| facts))
            .all(|facts| !facts.dispatch_uncertain)
    }
}

#[derive(Default)]
struct Condition {
    truth: Option<bool>,
    /// Its value where it is first read, under the literals known there.
    first: Option<bool>,
    edges: EdgeFacts,
    /// The facts where it holds, and where it does not.
    split: Option<[Option<Facts>; 2]>,
    /// Whether it is [`Reads::is_steady`].
    steady: bool,
}

impl Condition {
    /// What it is the first time.
    fn at_first(&self) -> Option<bool> {
        self.truth.or(self.first)
    }
}

/// Where the paths through an expression meet.
#[derive(Default)]
struct ExpressionPaths<'e> {
    /// [`Facts::conditional`] where the expression starts.
    entered: bool,
    ternaries: Vec<(Option<Facts>, Option<Facts>)>,
    /// The facts where each open `&&` or `||` skips its right side.
    skipped: Vec<Option<Facts>>,
    /// The last `&&` or `||` read, with the facts where it holds and where not.
    split: Option<(&'e ExprNode, [Option<Facts>; 2])>,
    /// The end of the script of the last operand, where that is a `catch`.
    caught: Option<CaughtEnd>,
}

/// How a `catch` script ends.
enum CaughtEnd {
    /// With these facts, where it completes.
    Completes(Box<Facts>),
    /// Always by an error, or another code, that its text states.
    Stops,
}

impl CaughtEnd {
    fn of(body: &Flow) -> Option<Self> {
        if let Some(facts) = &body.normal {
            return Some(Self::Completes(Box::new(facts.clone())));
        }
        let stated = |(code, facts): &(Option<Code>, Facts)| match code {
            Some(Code::Error) => facts.error_code.is_some(),
            code => code.is_some(),
        };
        (!body.stopped.is_empty() && body.stopped.iter().all(stated)).then_some(Self::Stops)
    }
}

/// The names a command of a condition binds when the condition holds.
struct TruthyOutputs {
    names: Vec<String>,
    /// `Bound` where the builtin is proven to run untraced, `Pending` where
    /// neither that nor a rebinding is.
    fact: Existence,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum UnbindEvidence {
    TracePossible,
    TraceFree,
    ExactCompletion,
}

/// What reading the scripts in order shows of each read.
#[derive(Default)]
struct ReadOrder {
    /// The places that reading a loop pass by pass, or a `trap`, proved bound.
    settled: FxHashSet<String>,
    /// The names that a test unset, which may have been skipped.
    unset_by_tests: FxHashSet<String>,
    log: Vec<LoggedRead>,
}

/// The commands that the scripts being read define.
#[derive(Default)]
struct DefinedHere {
    /// The tails of their names.
    names: FxHashSet<String>,
    writes: ScriptWrites,
}

impl DefinedHere {
    /// Whether these scripts have defined `name` before.
    fn defines_again(&mut self, name: &str) -> bool {
        let tail = tcl_syntax::naming::key_holder_and_tail(name).1;
        !self.names.insert(tail.to_owned())
    }
}

struct Reads<'a> {
    analyser: &'a Analyser,
    fu: &'a FunctionUnit,
    registry: &'a CommandRegistry,
    declared_heads: &'a FxHashSet<String>,
    execution_namespace: &'a str,
    command_mutations: Option<&'a crate::command_binding::ModuleCommandMutations>,
    map: &'a SourceMap<'a>,
    entry: &'a dyn Fn(&str) -> Existence,
    /// What `entry` has answered.
    entries: RefCell<FxHashMap<String, Existence>>,
    first: &'a mut std::collections::HashMap<String, Span>,
    complete: bool,
    may_have_trace: bool,
    unbind_evidence: UnbindEvidence,
    /// Whether the code around the scripts, or a script replayed so far, may
    /// have installed a variable trace.
    traced: bool,
    work_left: usize,
    guards: &'a Guards<'a>,
    /// What the commands may write that these scripts define.
    defined: DefinedHere,
    /// Whether an earlier pass of a loop around the host binds a name.
    rebinds: &'a dyn Fn(&str) -> bool,
    /// The guard of the scripts being replayed.
    guard: Option<Span>,
    order: ReadOrder,
    /// The end of the last `catch` script, and the depth of that `catch`.
    caught: Option<(u32, CaughtEnd)>,
    around: Around,
}

/// What the script being read is in.
#[derive(Clone, Copy, Default)]
struct Around {
    /// The depth of the innermost command substitution.
    bracket: Option<u32>,
    /// What takes an error.
    errors: Errors,
    /// Whether the script names its frame (`uplevel #0`).
    names_frame: bool,
    /// Whether a loop may run the script again.
    repeats: bool,
    /// Whether the script is one pass of a loop that is read pass by pass.
    one_pass: bool,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Errors {
    #[default]
    Escape,
    /// To a handler of a `try`.
    Handled,
    /// As by `catch`: what follows runs.
    Caught,
}

impl Around {
    fn may_stop(self) -> bool {
        self.errors == Errors::Caught && self.names_frame
    }
}

#[derive(Clone, Copy)]
enum InvocationTokens<'a> {
    // A sub-lexed script already carries document-absolute positions.
    Script(&'a [Token]),
    // CFG token snapshots may be relative to a cached procedure body.
    Cfg(&'a CommandTokens, u32),
}

impl InvocationTokens<'_> {
    fn base(self) -> u32 {
        match self {
            Self::Script(_) => 0,
            Self::Cfg(_, base) => base,
        }
    }

    fn case_list_token(self, index: usize) -> Option<Token> {
        match self {
            Self::Script(tokens) => tokens.get(index).copied(),
            Self::Cfg(tokens, base) => {
                if !tokens.arg_is_braced_literal(index) {
                    return None;
                }
                // Retain the representative token's span, including its
                // treatment of an empty word's closing delimiter.
                let span = absolute_span(*tokens.argv.get(index + 1)?, base);
                Some(Token::with_content_offset(TokenType::Str, span, 1))
            }
        }
    }
}

enum CaseScript<'a> {
    Word(&'a WordExpr, u32),
    Text(&'a str, u32),
}

enum CaseSelection {
    Body(usize),
    NoBody,
}

impl Reads<'_> {
    fn at_entry(&self, name: &str) -> Existence {
        if let Some(fact) = self.entries.borrow().get(name) {
            return *fact;
        }
        let fact = (self.entry)(name);
        self.entries.borrow_mut().insert(name.to_owned(), fact);
        fact
    }

    fn at(&self, facts: &Facts, name: &str) -> Existence {
        let place = &*facts.place(name);
        if let Some(&fact) = facts.places.get(place) {
            return fact;
        }
        if facts.links.reaches_unknown(place) {
            return Existence::Pending;
        }
        let name = if facts.links.place(name).is_some() {
            place
        } else {
            name
        };
        if let Some((array, _)) = crate::naming::split_element_ref(place)
            && let Some(base) = facts.places.get(array)
        {
            return match base {
                Existence::Unbound | Existence::Bound(BindingKind::Scalar) => Existence::Unbound,
                Existence::Bound(_) if facts.whole.contains(array) => Existence::Unbound,
                _ => Existence::Pending,
            };
        }
        if facts.opaque {
            return Existence::Pending;
        }
        match (self.at_entry(name), self.guard) {
            (Existence::Unbound | Existence::MayBound, Some(guard))
                if self.guards.may_rest_on(guard, name) =>
            {
                Existence::Pending
            }
            (fact, _) => fact,
        }
    }

    fn join(&self, slot: &mut Option<Facts>, incoming: Option<Facts>) {
        let Some(incoming) = incoming else { return };
        let Some(current) = slot else {
            *slot = Some(incoming);
            return;
        };
        let names: FxHashSet<_> = current
            .places
            .keys()
            .chain(incoming.places.keys())
            .collect();
        let mut offered = FxHashMap::default();
        let places = names
            .into_iter()
            .map(|name| {
                let before = self.at(current, name);
                let after = self.at(&incoming, name);
                let paths = [(&*current, before), (&incoming, after)];
                if let Some(later) = offered_on_paths(name, paths) {
                    offered.insert(name.clone(), later);
                }
                let fact = if before == Existence::Pending || after == Existence::Pending {
                    Existence::Pending
                } else {
                    before.join(after)
                };
                (name.clone(), fact)
            })
            .collect();
        current.written.extend(incoming.written);
        current.unbound.extend(incoming.unbound);
        current.unset_by_call.extend(incoming.unset_by_call);
        current
            .values
            .retain(|name, value| incoming.values.get(name) == Some(value));
        current
            .pass
            .values
            .retain(|name, value| incoming.pass.values.get(name) == Some(value));
        current.pass.steady &= incoming.pass.steady;
        current.whole.retain(|array| incoming.whole.contains(array));
        current.links.join(&incoming.links);
        *current = Facts {
            places,
            offered,
            links: std::mem::take(&mut current.links),
            written: std::mem::take(&mut current.written),
            unbound: std::mem::take(&mut current.unbound),
            unset_by_call: std::mem::take(&mut current.unset_by_call),
            values: std::mem::take(&mut current.values),
            pass: std::mem::take(&mut current.pass),
            whole: std::mem::take(&mut current.whole),
            opaque: current.opaque || incoming.opaque,
            dispatch_uncertain: current.dispatch_uncertain || incoming.dispatch_uncertain,
            conditional: current.conditional || incoming.conditional,
            error_code: std::mem::take(&mut current.error_code)
                .filter(|code| incoming.error_code.as_ref() == Some(code)),
        };
    }

    fn join_completion(&self, flow: &mut Flow, code: Option<Code>, incoming: Option<Facts>) {
        let Some(incoming) = incoming else { return };
        if code == Some(Code::Ok) {
            self.join(&mut flow.normal, Some(incoming));
        } else if let Some((_, facts)) = flow.stopped.iter_mut().find(|(path, _)| *path == code) {
            let mut joined = Some(std::mem::take(facts));
            self.join(&mut joined, Some(incoming));
            *facts = joined.unwrap_or_default();
        } else {
            flow.stopped.push((code, incoming));
        }
    }

    fn join_stopped(&self, flow: &mut Flow, stopped: Vec<(Option<Code>, Facts)>) {
        for (code, facts) in stopped {
            self.join_completion(flow, code, Some(facts));
        }
    }

    fn observe_completion(&self, flow: &mut Flow) {
        for (_, facts) in std::mem::take(&mut flow.stopped) {
            self.join(&mut flow.normal, Some(facts));
        }
    }

    fn take_completion(flow: &mut Flow, code: Code) -> Option<Facts> {
        let index = flow
            .stopped
            .iter()
            .position(|(path, _)| *path == Some(code))?;
        Some(flow.stopped.swap_remove(index).1)
    }

    /// Applies the existence facts a condition's edge proves.
    fn refine_existence(&self, flow: &mut Option<Facts>, edge: &[PlaceFact]) {
        for PlaceFact { place, fact, .. } in edge {
            let FactView::Domain(DomainFact::Existence(expected)) = fact else {
                continue;
            };
            let Some(facts) = flow.as_mut() else { return };
            match (self.at(facts, place), expected) {
                (Existence::Bound(_), Existence::Unbound)
                | (Existence::Unbound, Existence::Bound(_)) => {
                    *flow = None;
                }
                (Existence::Pending | Existence::MayBound, _) => {
                    let place = facts.place(place).into_owned();
                    facts.places.insert(place, *expected);
                }
                _ => {}
            }
        }
    }

    fn read(&mut self, flow: &mut Flow, name: &str, span: Span) {
        let Some(facts) = flow.normal.as_mut() else {
            return;
        };
        let fact = self.at(facts, name);
        let place = facts.place(name).into_owned();
        // Code the module cannot see is taken to set a global by its full name,
        // unless the script itself unset it on some path.
        let shared = [name, &place]
            .iter()
            .any(|name| tcl_syntax::naming::is_qualified(name.as_bytes()))
            && !facts.unset_on_some_path(name);
        let offered = facts.offered.get(&place) == Some(&true);
        let bound = matches!(fact, Existence::Bound(_)) && self.order.settled.contains(&place);
        // A guard may have asked about it, or a handler expect the error.
        let is_gone = fact == Existence::Unbound
            && facts.is_certain()
            && !facts.conditional
            && self.around.errors == Errors::Escape;
        self.order.log.push(LoggedRead {
            name: name.to_owned(),
            span,
            bound,
            gone: is_gone
                && facts.unbound.contains(globalless(&place))
                && !self.order.unset_by_tests.contains(globalless(&place)),
        });
        if facts.conditional && (self.rebinds)(&place) {
            // The path that goes on found it bound.
            if matches!(fact, Existence::Unbound | Existence::MayBound) {
                facts
                    .places
                    .insert(place, Existence::Bound(BindingKind::Either));
            }
            return;
        }
        if (fact == Existence::Unbound || (fact == Existence::MayBound && !shared && !offered))
            && !self.guards.error_was_caught(name, span)
        {
            // `catch {set b}` may be how a test looks at what its helper unset.
            if !(self.around.errors > Errors::Escape && facts.unset_by_call.contains(&place)) {
                self.first
                    .entry(name.to_owned())
                    .and_modify(|first| {
                        if span.start() < first.start() {
                            *first = span;
                        }
                    })
                    .or_insert(span);
            }
            let failed = flow.normal.clone();
            self.join_completion(flow, Some(Code::Error), failed);
            if fact == Existence::Unbound {
                flow.normal = None;
            }
        }
    }

    fn words(&mut self, words: &[WordExpr], base: u32, flow: &mut Flow, depth: u32) {
        let around = flow.offered();
        for word in words {
            self.word(word, base, flow, depth);
        }
        flow.read_no_later(&around);
    }

    fn word(&mut self, word: &WordExpr, base: u32, flow: &mut Flow, depth: u32) {
        match word {
            WordExpr::Variable { source, .. } => {
                self.variable(base + source.span.start(), flow, depth);
            }
            WordExpr::CommandSubstitution { source, spelling } => {
                let around = flow.offered();
                self.substitution(spelling, base + source.span.start(), flow, depth);
                Self::may_look_for(spelling, flow);
                flow.read_later(&around);
            }
            WordExpr::Template { parts, .. } => {
                for part in parts {
                    match part {
                        WordPart::Variable { source, .. } => {
                            self.variable(base + source.span.start(), flow, depth);
                        }
                        WordPart::CommandSubstitution { source, spelling } => {
                            let around = flow.offered();
                            self.substitution(spelling, base + source.span.start(), flow, depth);
                            Self::may_look_for(spelling, flow);
                            flow.read_later(&around);
                        }
                        WordPart::Text { .. } | WordPart::Opaque { .. } => {}
                    }
                }
            }
            WordExpr::Expand { word, .. } => self.word(word, base, flow, depth),
            WordExpr::Literal { .. } | WordExpr::BracedLiteral { .. } | WordExpr::Opaque { .. } => {
            }
        }
    }

    /// A command in brackets may look whether a variable that a helper unset
    /// is there (`set e [info exists b]`), and what follows depends on it.
    fn may_look_for(spelling: &str, flow: &mut Flow) {
        let Some(facts) = flow.normal.as_mut() else {
            return;
        };
        let found = |name: &&String| spellings_in(spelling, name).next().is_some();
        let found: Vec<_> = facts.unset_by_call.iter().filter(found).cloned().collect();
        for name in found {
            facts.write_place(name, Existence::Pending);
        }
    }

    fn substitution(&mut self, spelling: &str, base: u32, flow: &mut Flow, depth: u32) {
        if let Some(script) = spelling
            .strip_prefix('[')
            .and_then(|text| text.strip_suffix(']'))
        {
            self.bracketed(script, base + 1, flow, depth + 1);
        }
    }

    /// The script of a command substitution.
    fn bracketed(&mut self, script: &str, base: u32, flow: &mut Flow, depth: u32) {
        let outer = self.around.bracket.replace(depth);
        self.script(script, base, flow, depth);
        self.around.bracket = outer;
    }

    fn variable(&mut self, base: u32, flow: &mut Flow, depth: u32) {
        let Some(text) = self.analyser.source.get(base as usize..) else {
            return;
        };
        let config = self.analyser.lexer_config();
        let Ok(Some(var)) = word_parts::scan_var_ref(text.as_bytes(), 0, config) else {
            return;
        };
        let Ok(len) = u32::try_from(var.next) else {
            return;
        };
        if let Some(index) = var.index.and_then(|index| std::str::from_utf8(index).ok())
            && let Some(open) = text[..var.next].find('(')
            && let Ok(offset) = u32::try_from(open + 1)
        {
            self.substitute_text(index, base + offset, flow, depth + 1);
        }
        let read = text.get(..var.next).unwrap_or_default();
        let name = tcl_syntax::naming::element_var_name_for_style(read, config.braced_var);
        if var.index.is_some()
            && let Ok(array) = std::str::from_utf8(var.name)
            && name == array
            && flow.normal.as_ref().is_some_and(|facts| {
                matches!(
                    self.at(facts, array),
                    Existence::Bound(_) | Existence::Pending
                )
            })
        {
            return;
        }
        self.read(flow, name, Span::new(base, base + len));
    }

    fn substitute_text(&mut self, text: &str, base: u32, flow: &mut Flow, depth: u32) {
        use word_parts::{SubstFlags, WordPart as Part};
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            return;
        }
        let config = self.analyser.lexer_config();
        for component in
            word_parts::decompose_spanned(text.as_bytes(), SubstFlags::default(), config)
        {
            let Ok(start) = u32::try_from(component.start) else {
                return;
            };
            match component.part {
                Part::Variable(_) => {
                    self.variable(base + start, flow, depth);
                }
                Part::Command(script) => {
                    if let Ok(script) = std::str::from_utf8(script) {
                        self.bracketed(script, base + start + 1, flow, depth + 1);
                    }
                }
                Part::Text(_) | Part::ParseError(_) => {}
            }
        }
    }

    fn script_word(&mut self, word: &WordExpr, base: u32, flow: &mut Flow, depth: u32) {
        if let Some((text, start)) = source_literal_word(word, base) {
            self.script(text, start, flow, depth + 1);
        } else {
            self.unknown_script(flow);
        }
    }

    /// Runs the script that an option of a test gives.
    fn phase_script(&mut self, word: &WordExpr, base: u32, flow: &mut Flow, depth: u32) {
        if self.listed_command(word, base, flow, depth).is_none() {
            self.script_word(word, base, flow, depth);
        }
    }

    /// Runs the command that `word` lists (`[list set b]`), where each of its
    /// words is a literal.
    fn listed_command(
        &mut self,
        word: &WordExpr,
        base: u32,
        flow: &mut Flow,
        depth: u32,
    ) -> Option<()> {
        let WordExpr::CommandSubstitution { source, spelling } = word else {
            return None;
        };
        let script = spelling.strip_prefix('[')?.strip_suffix(']')?;
        let start = base + source.span.start() + 1;
        let config = self.analyser.lexer_config();
        let segments = segment_commands_with_offset_and_config(script, start, config);
        let [segment] = segments.as_slice() else {
            return None;
        };
        let map = map_of(self.map, script, start);
        let tokens = CommandTokens::from_segmented(&map, config, segment);
        let (head, words) = tokens.word_exprs.split_first()?;
        let verdict = (self.analyser.head_identities)
            .verdict_at(segment.texts.first()?, head.source().span.start());
        let HeadVerdict::Builtin(target) = verdict else {
            return None;
        };
        let values = arguments(words);
        let listing = InvocationWords::structured(InvocationWord::Literal(&target), &values);
        let resolution = self
            .registry
            .resolve_structured_invocation(listing, self.registry.own_surface_query());
        let lists = resolution.resolved()?.semantics.operation
            == SemanticOperationId::Intrinsic(IntrinsicId::ListConstruct);
        let literal = |word: &WordExpr| {
            matches!(
                word,
                WordExpr::Literal { .. } | WordExpr::BracedLiteral { .. }
            )
        };
        if !lists || words.is_empty() || !words.iter().all(literal) {
            return None;
        }
        self.command(
            words,
            InvocationTokens::Script(&segment.arg_tokens()[1..]),
            flow,
            depth + 1,
        );
        Some(())
    }

    fn unknown_script(&self, flow: &mut Flow) {
        if let Some(facts) = &flow.normal {
            let unknown = Some(Facts {
                links: facts.links.clone(),
                conditional: facts.conditional,
                opaque: true,
                dispatch_uncertain: true,
                ..Facts::default()
            });
            self.join_completion(flow, None, unknown.clone());
            flow.normal = unknown;
        }
    }

    fn script(&mut self, text: &str, base: u32, flow: &mut Flow, depth: u32) {
        if flow.normal.is_none() || MAX_BRACKET_TEXT_DEPTH.exceeded(depth) || !self.complete {
            return;
        }
        let Some(left) = self.work_left.checked_sub(text.len().saturating_add(1)) else {
            self.complete = false;
            return;
        };
        self.work_left = left;
        let config = self.analyser.lexer_config();
        let map = map_of(self.map, text, base);
        let around = flow.offered();
        for seg in segment_commands_with_offset_and_config(text, base, config) {
            // As for two statements: what `scan` was given is taken to be set.
            flow.read_later(&around);
            let seg = self.with_unpacked_options(seg);
            let tokens = CommandTokens::from_segmented(&map, config, &seg);
            self.command(
                &tokens.word_exprs,
                InvocationTokens::Script(seg.arg_tokens()),
                flow,
                depth,
            );
            if !self.complete || flow.normal.is_none() {
                break;
            }
        }
    }

    fn with_unpacked_options(&self, command: SegmentedCommand) -> SegmentedCommand {
        let head = command.argv.first().zip(command.texts.first());
        head.and_then(|(token, head)| {
            let name = self
                .analyser
                .head_identities
                .head_words(head, token.span.start())
                .resolved;
            let spec = self.registry.get(name)?;
            unpacked(
                &self.analyser.source,
                spec,
                &command,
                self.analyser.lexer_config(),
            )
        })
        .unwrap_or(command)
    }

    /// The words of the one command in `text`, which run before it does.
    fn header(&mut self, text: &str, base: u32, flow: &mut Flow) -> Option<()> {
        let config = self.analyser.lexer_config();
        let segments = segment_commands_with_offset_and_config(text, base, config);
        let [segment] = segments.as_slice() else {
            return None;
        };
        let map = map_of(self.map, text, base);
        let tokens = CommandTokens::from_segmented(&map, config, segment);
        self.words(&tokens.word_exprs, 0, flow, 0);
        Some(())
    }

    fn expression(
        &mut self,
        word: &WordExpr,
        origin: u32,
        flow: &mut Flow,
        depth: u32,
    ) -> Condition {
        let Some((text, base)) = source_literal_word(word, origin) else {
            return Condition::default();
        };
        let expr = crate::parse_expr_for_profile(text, self.registry.profile());
        self.expression_tree(&expr, base, flow, depth)
    }

    /// The parsed expression whose text starts at `base`.
    fn expression_tree(
        &mut self,
        expr: &ExprNode,
        base: u32,
        flow: &mut Flow,
        depth: u32,
    ) -> Condition {
        use crate::tcl_expr_eval::{FoldPolicy, constant_condition};
        use crate::var_refs::{ExpressionStep, VarReferenceScanner, VarScanOptions};

        let policy = FoldPolicy::from_registry(self.registry);
        let config = self.analyser.lexer_config();
        let dispatch_uncertain = flow
            .normal
            .as_ref()
            .is_none_or(|facts| facts.opaque || facts.dispatch_uncertain);
        let brackets = bracket_offsets(expr);
        let analyser = self.analyser;
        let trusted = |head: &str| {
            !dispatch_uncertain
                && brackets.iter().all(|start| {
                    matches!(
                        analyser.head_identities.verdict_at(head, base + start + 1),
                        HeadVerdict::Builtin(target)
                            if target.trim_start_matches("::") == head.trim_start_matches("::")
                    )
                })
        };
        let reading = ConditionReading {
            registry: self.registry,
            config,
            policy,
            trusted: &trusted,
        };
        let mut scanner = VarReferenceScanner::with_config(
            VarScanOptions {
                include_var_read_roles: true,
                element_qualified: true,
                ..Default::default()
            },
            config,
        );
        let mut paths = ExpressionPaths {
            entered: flow.is_conditional(),
            ..ExpressionPaths::default()
        };
        let around = flow.offered();
        crate::var_refs::visit_expression_paths_before_error(expr, policy, &mut |step| {
            match step {
                ExpressionStep::Operand { node, .. } => {
                    match node {
                        ExprNode::Var { text, start, .. } => {
                            let name = tcl_syntax::naming::element_var_name_for_style(
                                text,
                                config.braced_var,
                            );
                            if !scanner.expression_guards_read(expr, name, reading) {
                                self.variable(base + start, flow, depth);
                            }
                        }
                        ExprNode::Command { text, start, .. } => {
                            self.caught = None;
                            let around = flow.offered();
                            self.substitution(text, base + start, flow, depth);
                            let edges = local_predicate_edges(node, reading, flow.normal.as_ref());
                            if edges.on_true.is_empty() {
                                Self::may_look_for(text, flow);
                            }
                            flow.read_later(&around);
                            let caught = self.caught.take();
                            paths.caught = caught
                                .filter(|&(at, _)| at == depth + 1)
                                .map(|(_, facts)| facts);
                        }
                        ExprNode::String { text, start, .. } => {
                            if let Some(text) = tcl_syntax::expr::ast::quoted_string_body(text) {
                                self.substitute_text(text, base + start + 1, flow, depth);
                            }
                        }
                        _ => {}
                    }
                    return flow.normal.is_none();
                }
                step => {
                    // The operand that follows may run because the name is unset.
                    if matches!(
                        step,
                        ExpressionStep::Fork { .. } | ExpressionStep::Rhs { .. }
                    ) {
                        flow.read_no_later(&around);
                    }
                    self.meet(step, &mut paths, (base, reading), flow);
                }
            }
            false
        });
        flow.read_no_later(&around);
        let split = self.split(expr, &mut paths, (base, reading), flow);
        if !dispatch_uncertain && self.divides_by_zero(expr, policy, flow.normal.as_ref()) {
            self.fail(flow, Some("ARITH DIVZERO {divide by zero}".to_owned()));
        }
        Condition {
            truth: constant_condition(expr, policy),
            first: self.first_truth(expr, reading, flow.normal.as_ref()),
            edges: local_predicate_edges(expr, reading, flow.normal.as_ref()),
            split: Some(split),
            steady: self.is_steady(expr, reading),
        }
    }

    /// Whether `expr` reads no variable, and asks only builtins whose answer
    /// nothing in the program decides, such as the clock.
    fn is_steady(&self, expr: &ExprNode, reading: ConditionReading<'_>) -> bool {
        let is_volatile = |script: &str| {
            let segments =
                segment_commands_with_offset_and_config(script, 0, self.analyser.lexer_config());
            let [segment] = segments.as_slice() else {
                return false;
            };
            let words: Vec<_> = segment.args().iter().map(String::as_str).collect();
            let words: Vec<_> = words.into_iter().map(InvocationWord::Literal).collect();
            let listing =
                InvocationWords::structured(InvocationWord::Literal(segment.name()), &words);
            let resolution = (self.registry)
                .resolve_structured_invocation(listing, self.registry.own_surface_query());
            let literal = |token: &Token| matches!(token.kind, TokenType::Esc | TokenType::Str);
            (reading.trusted)(segment.name())
                && segment.arg_tokens().iter().all(literal)
                && (resolution.resolved()).is_some_and(|call| {
                    call.semantics.result_stability == ResultStability::Volatile
                })
        };
        let brackets = brackets(expr);
        !brackets.is_empty()
            && self.variables(expr).is_empty()
            && brackets.iter().all(|(_, text)| {
                (text.strip_prefix('['))
                    .and_then(|text| text.strip_suffix(']'))
                    .is_some_and(is_volatile)
            })
    }

    /// Follow one step at which the paths through an expression part or meet.
    fn meet<'e>(
        &self,
        step: crate::var_refs::ExpressionStep<'e>,
        paths: &mut ExpressionPaths<'e>,
        reading: (u32, ConditionReading<'_>),
        flow: &mut Flow,
    ) {
        use crate::var_refs::ExpressionStep;
        match step {
            ExpressionStep::Fork { condition } => {
                let [holds, fails] = self.split(condition, paths, reading, flow);
                paths.ternaries.push((fails, None));
                flow.normal = holds;
            }
            ExpressionStep::Alternate { completes } => {
                if let Some((incoming, on_true)) = paths.ternaries.last_mut() {
                    let outgoing = std::mem::replace(&mut flow.normal, incoming.clone());
                    *on_true = completes.then_some(outgoing).flatten();
                }
            }
            ExpressionStep::Merge { completes } => {
                if let Some((_, on_true)) = paths.ternaries.pop() {
                    if !completes {
                        flow.normal = None;
                    }
                    self.join(&mut flow.normal, on_true);
                }
            }
            ExpressionStep::Rhs { left, required } => {
                let [holds, fails] = self.split(left, paths, reading, flow);
                let (runs, skips) = if required {
                    (holds, fails)
                } else {
                    (fails, holds)
                };
                paths.skipped.push(skips);
                flow.normal = runs;
            }
            ExpressionStep::ShortCircuit {
                node,
                right,
                required,
            } => {
                let [mut holds, mut fails] = self.split(right, paths, reading, flow);
                let skips = paths.skipped.pop().flatten();
                self.join(&mut flow.normal, skips.clone());
                self.join(if required { &mut fails } else { &mut holds }, skips);
                paths.split = Some((node, [holds, fails]));
            }
            ExpressionStep::Operand { .. } | ExpressionStep::MathCall { .. } => {}
        }
        flow.set_conditional(
            paths.entered || !paths.ternaries.is_empty() || !paths.skipped.is_empty(),
        );
    }

    /// The facts where `node`, which has just been read, holds and where not.
    fn split(
        &self,
        node: &ExprNode,
        paths: &mut ExpressionPaths<'_>,
        (base, reading): (u32, ConditionReading<'_>),
        flow: &Flow,
    ) -> [Option<Facts>; 2] {
        let (mut inner, mut negated) = (node, false);
        while let ExprNode::Unary {
            op: UnaryOp::Not | UnaryOp::WordNot,
            operand,
        } = inner
        {
            (inner, negated) = (operand, !negated);
        }
        let mut halves = match paths.split.take() {
            Some((split, halves)) if std::ptr::eq(split, inner) => halves,
            _ => {
                let mut halves = [flow.normal.clone(), flow.normal.clone()];
                let edges = local_predicate_edges(inner, reading, flow.normal.as_ref());
                self.refine_existence(&mut halves[0], &edges.on_true);
                self.refine_existence(&mut halves[1], &edges.on_false);
                for (half, truth) in halves.iter_mut().zip([true, false]) {
                    if let Some((command, count)) = truthy_command(inner, truth) {
                        let outputs = self.truthy_outputs(command, count, base, half.as_ref());
                        self.refine_outputs(half, outputs.as_ref());
                    }
                }
                if let (Some(caught), Some(half)) = (&paths.caught, zero_half(inner)) {
                    match caught {
                        CaughtEnd::Completes(facts) => self.refine_caught(&mut halves[half], facts),
                        CaughtEnd::Stops => halves[half] = None,
                    }
                }
                halves
            }
        };
        if negated {
            halves.reverse();
        }
        halves
    }

    fn first_truth(
        &self,
        expr: &ExprNode,
        reading: ConditionReading<'_>,
        facts: Option<&Facts>,
    ) -> Option<bool> {
        let facts = facts?;
        let mut env = self.known_values(expr, facts);
        if self.knows_values() {
            for name in self.variables(expr) {
                if let Some(value) = facts.pass.values.get(&*facts.place(name)) {
                    env.insert(name.to_owned(), EnvValue::Str(value.clone()));
                }
            }
        }
        let folded = self.fold_brackets(expr, reading, facts);
        if env.is_empty() && folded.is_none() {
            return None;
        }
        let expr = folded.as_ref().unwrap_or(expr);
        eval_tcl_expr_with_policy(expr, &env, reading.policy).map(|value| value.is_truthy())
    }

    /// `expr` with the value of each bracket that `facts` decide, if there is one.
    fn fold_brackets(
        &self,
        expr: &ExprNode,
        reading: ConditionReading<'_>,
        facts: &Facts,
    ) -> Option<ExprNode> {
        if facts.opaque || brackets(expr).is_empty() {
            return None;
        }
        let (mut folded, mut found) = (expr.clone(), false);
        let mut pending = vec![&mut folded];
        while let Some(node) = pending.pop() {
            let value = match &*node {
                ExprNode::Command { text, .. } => self.fold_bracket(text, reading.trusted, facts),
                _ => None,
            };
            if let Some(text) = value {
                found = true;
                *node = ExprNode::CompiledWord { text, braced: true };
                continue;
            }
            match node {
                ExprNode::Unary { operand, .. } => pending.push(operand),
                ExprNode::Binary { left, right, .. } => pending.extend([&mut **left, right]),
                ExprNode::Ternary {
                    condition,
                    true_branch,
                    false_branch,
                    ..
                } => pending.extend([&mut **condition, true_branch, false_branch]),
                ExprNode::Call { args, .. } => pending.extend(args),
                _ => {}
            }
        }
        found.then_some(folded)
    }

    /// The value of `text`, one bracketed command.
    fn fold_bracket(
        &self,
        text: &str,
        trusts: &dyn Fn(&str) -> bool,
        facts: &Facts,
    ) -> Option<String> {
        let script = text.strip_prefix('[')?.strip_suffix(']')?;
        let context = crate::const_subst::ConstSubstCtx {
            registry: self.registry,
            resolution_namespace: self.execution_namespace,
            version: self.analyser.profile.const_fold_version(),
            defining_class: None,
            trusts,
            lookup_var: &|name| {
                let known = facts.values.get(&*facts.place(name));
                known.filter(|_| self.knows_values()).cloned()
            },
            availability: None,
            source_encoding: self.analyser.source_encoding,
        };
        context.fold_cmd_subst(script)
    }

    /// Whether a variable still holds the literal it was last given: no trace
    /// may have changed it.
    fn knows_values(&self) -> bool {
        self.unbind_evidence != UnbindEvidence::TracePossible || !self.traced
    }

    /// The literals the variables of `expr` hold, where no trace may say
    /// otherwise.
    fn known_values(&self, expr: &ExprNode, facts: &Facts) -> Env {
        if !self.knows_values() || facts.values.is_empty() {
            return Env::new();
        }
        self.variables(expr)
            .into_iter()
            .filter_map(|name| {
                let value = facts.values.get(&*facts.place(name))?;
                Some((name.to_owned(), EnvValue::Str(value.clone())))
            })
            .collect()
    }

    fn divides_by_zero(
        &self,
        expr: &ExprNode,
        policy: crate::tcl_expr_eval::FoldPolicy,
        facts: Option<&Facts>,
    ) -> bool {
        facts.is_some_and(|facts| divides_by_zero(expr, &self.known_values(expr, facts), policy))
    }

    /// The script stops here with an error, whose `-errorcode` is `code`.
    fn fail(&self, flow: &mut Flow, code: Option<String>) {
        let failed = flow.normal.take().map(|facts| Facts {
            error_code: code,
            ..facts
        });
        self.join_completion(flow, Some(Code::Error), failed);
    }

    /// The variables `expr` reads directly, as it spells them.
    fn variables<'e>(&self, expr: &'e ExprNode) -> Vec<&'e str> {
        let braced = self.analyser.lexer_config().braced_var;
        let mut found = Vec::new();
        visit_operands(expr, &mut |node| {
            if let ExprNode::Var { text, .. } = node {
                found.push(tcl_syntax::naming::element_var_name_for_style(text, braced));
            }
        });
        found
    }

    /// What `expr`, a command whose result is true, or a count of at least
    /// `count` where it counts what it wrote, has written.
    fn truthy_outputs(
        &self,
        expr: &ExprNode,
        count: usize,
        base: u32,
        facts: Option<&Facts>,
    ) -> Option<TruthyOutputs> {
        let ExprNode::Command { text, start, .. } = expr else {
            return None;
        };
        let facts = facts?;
        if facts.opaque {
            return None;
        }
        let script = text.strip_prefix('[')?.strip_suffix(']')?;
        let config = self.analyser.lexer_config();
        let segments = segment_commands_with_offset_and_config(script, base + start + 1, config);
        let [segment] = segments.as_slice() else {
            return None;
        };
        let map = map_of(self.map, script, base + start + 1);
        let tokens = CommandTokens::from_segmented(&map, config, segment);
        let (head, args) = tokens.word_exprs.split_first()?;
        let lookup = resolved_head(self.analyser, head, 0)?;
        let source_head = effective_invocation_word(head, &config, self.analyser.word_rules());
        let source_head = source_head.as_registry_word().literal()?;
        if is_declared_head(self.declared_heads, self.execution_namespace, &lookup) {
            return None;
        }
        let mut candidates = bareword_resolution_candidates(self.execution_namespace, source_head);
        candidates.push(lookup.clone());
        let mutations = self.command_mutations?;
        if candidates
            .iter()
            .any(|name| mutations.names_rebinding_of(name))
        {
            return None;
        }
        let proven = !facts.dispatch_uncertain
            && self.unbind_evidence != UnbindEvidence::TracePossible
            && candidates
                .iter()
                .all(|name| mutations.observed_binding_is_the_builtin(name));
        let args = arguments(args);
        let words = InvocationWords::structured(InvocationWord::Literal(&lookup), &args);
        let resolution = self
            .registry
            .resolve_structured_invocation(words, self.registry.own_surface_query());
        let call = resolution.resolved()?;
        let written = if call.semantics.value.semantics().is_some_and(
            tcl_registry::value_transfer::CommandSemantics::truthy_result_writes_outputs,
        ) {
            usize::MAX
        } else {
            let traits = call.semantics.traits;
            traits
                .contains(Traits::CONDITIONAL_VARIABLE_WRITE)
                .then_some(count)?
        };
        let names = call
            .arg_roles()?
            .into_iter()
            .filter(|&(_, role)| role == ArgRole::VarWrite)
            .take(written)
            .filter_map(|(index, _)| words.arguments().literal_at(index))
            .filter(|name| {
                tcl_syntax::naming::is_bare_var_name(name)
                    && !tcl_syntax::naming::is_qualified(name.as_bytes())
            })
            .map(str::to_owned)
            .collect();
        let fact = if proven {
            Existence::Bound(BindingKind::Scalar)
        } else {
            Existence::Pending
        };
        Some(TruthyOutputs { names, fact })
    }

    /// Take what the end of a `catch` script binds, for the path on which the
    /// script completed.
    fn refine_caught(&self, path: &mut Option<Facts>, caught: &Facts) {
        let Some(facts) = path else { return };
        for (name, &fact) in &caught.places {
            if matches!(fact, Existence::Bound(_)) && self.at(facts, name) == Existence::MayBound {
                facts.write(name, fact);
            }
        }
    }

    /// Narrow `path` to where `condition`, just read there, is `truth`.
    fn assume(path: &mut Option<Facts>, condition: &Condition, truth: bool) {
        if let (Some(_), Some(split)) = (&path, &condition.split) {
            path.clone_from(&split[usize::from(!truth)]);
        }
    }

    fn refine_outputs(&self, path: &mut Option<Facts>, outputs: Option<&TruthyOutputs>) {
        if let (Some(facts), Some(outputs)) = (path, outputs) {
            for name in &outputs.names {
                if outputs.fact != Existence::Pending
                    || matches!(
                        self.at(facts, name),
                        Existence::Unbound | Existence::MayBound
                    )
                {
                    facts.write(name, outputs.fact);
                }
            }
        }
    }

    fn command(
        &mut self,
        words: &[WordExpr],
        tokens: InvocationTokens<'_>,
        flow: &mut Flow,
        depth: u32,
    ) {
        let base = tokens.base();
        self.words(words, base, flow, depth);
        if flow.normal.is_none() {
            return;
        }
        let Some((head, args)) = words.split_first() else {
            return;
        };
        let Some(lookup) = resolved_head(self.analyser, head, base) else {
            if let ([], Some((text, start))) = (args, expanded_command(head, base)) {
                self.script(text, start, flow, depth + 1);
                return;
            }
            self.unknown_command(flow);
            self.replaced_command(head, &arguments(args), base, flow);
            return;
        };
        if is_declared_head(self.declared_heads, self.execution_namespace, &lookup) {
            self.declared_command(&lookup, &arguments(args), flow);
            return;
        }
        let values = arguments(args);
        let invocation_words =
            InvocationWords::structured(InvocationWord::Literal(&lookup), &values);
        let resolution = self
            .registry
            .resolve_structured_invocation(invocation_words, self.registry.own_surface_query());
        let Some(call) = resolution.resolved() else {
            let at = head.source().span.start() + base;
            // All that a procedure known to unset runs is known: it replaces no
            // command, and stops a script no more than the builtin would.
            if self.guards.unset_by_call(&lookup, at).is_empty() {
                self.unknown_command(flow);
            }
            if !self.guards.defines(&lookup, at) {
                let written = self.guards.written_by_script_definition(&lookup);
                let written = written.unwrap_or_else(|| self.defined.writes.clone());
                self.may_write(written.0, flow);
                Self::may_write_given(&values, flow);
                return;
            }
            self.defined_command(&lookup, &values, at, flow);
            return;
        };
        if let Some(test) = (self.registry.get(&lookup)).and_then(|spec| spec.test_call) {
            match test.scripts(call.words.arguments()) {
                Some(phases) => self.nested_test(args, base, phases, flow, depth),
                None => self.unknown_script(flow),
            }
            return;
        }
        if (self.dictionary_body(&call, args, base, flow, depth)).is_some() {
            return;
        }
        let writes = self.registry.variable_write_projection(call.words);
        let initialises = call.semantics.safe_on_uninit.is_some_and(|surface| {
            tcl_dialect::model::surface_admits(surface, self.registry.own_surface_query().as_ref())
        });
        self.read_inputs(&call, args, base, &writes, initialises, flow);
        if flow.normal.is_none() {
            return;
        }
        let opaque_body =
            if let Some(case) = self.registry.get(&lookup).and_then(|spec| spec.case_list) {
                if self
                    .case_scripts(case, &call, args, tokens, flow, depth)
                    .is_none()
                {
                    self.unknown_command(flow);
                }
                false
            } else if self.try_scripts(&call, args, base, flow, depth).is_some() {
                false
            } else if let Some(plan) = call.clause_plan().filter(|plan| plan.defect.is_none()) {
                self.clauses(&call, &plan, args, tokens, flow, depth);
                false
            } else {
                self.unplanned_invocation(&call, args, base, flow, depth)
            };
        if self.runs_in_another_frame(&call) {
            self.other_frame_script(&call, (head, args), base, flow, depth);
        } else if (call.semantics.traits).contains(Traits::DEFERS_BODY)
            && !call.semantics.traits.contains(Traits::DEFINES_PROCEDURE)
        {
            // It runs in the event loop, which any later command may enter.
            let command = whole_span(&self.analyser.source, (head, args), base);
            match (
                self.guards.written_by_command(command, "::"),
                &mut flow.normal,
            ) {
                (None, Some(facts)) => facts.widen_places(),
                (written, _) => self.may_write(written, flow),
            }
        }
        let before = flow.normal.as_ref().filter(|_| self.around.may_stop());
        let before = before.cloned();
        let command = whole_span(&self.analyser.source, (head, args), base);
        self.effects(&call, args, writes, initialises, command, flow);
        self.may_fail(&call, (head, args), base, before, flow);
        if opaque_body {
            self.unknown_script(flow);
        }
    }

    /// Runs the scripts of a test. As it may be skipped, or expect an error, it
    /// leaves no read certain to fail.
    fn nested_test(
        &mut self,
        args: &[WordExpr],
        base: u32,
        phases: OrderedCallerScripts,
        flow: &mut Flow,
        depth: u32,
    ) {
        let logged = self.order.log.len();
        let before = flow.normal.as_ref().map(|facts| facts.unbound.clone());
        self.phases(args, base, phases, flow, depth);
        for read in self.order.log.iter_mut().skip(logged) {
            read.gone = false;
        }
        if let (Some(before), Some(facts)) = (before, &flow.normal) {
            let unset = facts.unbound.difference(&before).cloned();
            self.order.unset_by_tests.extend(unset);
        }
    }

    /// In a caught script that names its frame, an error may end the script at
    /// `call`, which is taken to have written what it is known to write. The
    /// scripts of a command are read on their own.
    fn may_fail(
        &self,
        call: &ResolvedInvocation<'_, '_>,
        (head, args): (&WordExpr, &[WordExpr]),
        base: u32,
        before: Option<Facts>,
        flow: &mut Flow,
    ) {
        let Some(before) = before else {
            return;
        };
        let command = whole_span(&self.analyser.source, (head, args), base);
        let roles = call.arg_roles().unwrap_or_default();
        if !roles.iter().any(|(_, role)| *role == ArgRole::Body)
            && self.guards.may_fail_itself(command)
        {
            let known = |after: &&Facts| before.opaque || !after.opaque;
            let failed = flow.normal.as_ref().map(|after| {
                let after = Some(after).filter(known);
                after.unwrap_or(&before).clone()
            });
            self.join_completion(flow, Some(Code::Error), failed);
        }
    }

    fn case_scripts(
        &mut self,
        case: &tcl_registry::CaseListSpec,
        call: &ResolvedInvocation<'_, '_>,
        args: &[WordExpr],
        tokens: InvocationTokens<'_>,
        flow: &mut Flow,
        depth: u32,
    ) -> Option<()> {
        use crate::value_transfer::{WordForm, literal_selection, literal_selection_with_list};

        let facts = flow.normal.as_ref()?;
        if facts.opaque || facts.dispatch_uncertain {
            return None;
        }
        let (shape, inline) = call.case_invocation()?;
        let word_values = call.words.arguments();
        let words: Vec<_> = args
            .iter()
            .enumerate()
            .map(|(index, word)| {
                let Some(value) = word_values.literal_at(index) else {
                    return ("", WordForm::Unproven);
                };
                (value, case_word_form(word))
            })
            .collect();
        let writes = self.registry.variable_write_projection(call.words);
        if !writes.literal_names.is_empty() || writes.opaque_variable_frame {
            return None;
        }
        let subject = self.known_word(args, facts);
        let value = subject.as_ref().map(|(_, value)| value.as_str());
        let is_subject = |selection: &crate::value_transfer::LiteralSelection| {
            (subject.as_ref()).is_none_or(|(index, _)| selection.subject == *index)
        };
        if let Some(index) = shape.clause_list_index {
            let WordExpr::BracedLiteral { text, .. } = args.get(index)? else {
                return None;
            };
            let list = crate::segmenter::read_case_list_clauses(
                &self.analyser.source,
                text,
                tokens.case_list_token(index)?,
                case,
                self.analyser.lexer_config(),
            );
            if !list.exact {
                return None;
            }
            let elements: Vec<_> = list
                .clauses
                .iter()
                .flat_map(|((pattern, _), (body, _))| [pattern.as_str(), body.as_str()])
                .collect();
            let selected = literal_selection_with_list(
                self.registry,
                call.canonical_command,
                &words,
                value,
                (index, &elements),
            )
            .filter(is_subject);
            let scripts = self.case_list_scripts(case, &list)?;
            let final_pattern = list
                .clauses
                .last()
                .map(|((pattern, _), _)| pattern.as_str());
            self.case_paths(
                case,
                selected.as_ref(),
                &scripts,
                final_pattern,
                flow,
                depth,
            );
        } else {
            let selected = literal_selection(self.registry, call.canonical_command, &words, value)
                .filter(is_subject);
            let scripts: Vec<_> = inline
                .iter()
                .map(|clause| {
                    clause
                        .body_index
                        .and_then(|index| args.get(index))
                        .filter(|_| {
                            clause
                                .body_index
                                .and_then(|index| word_values.literal_at(index))
                                != case.fallthrough_body
                        })
                        .map(|word| CaseScript::Word(word, tokens.base()))
                })
                .collect();
            let final_pattern = inline
                .last()
                .and_then(|clause| word_values.literal_at(clause.pattern_index));
            self.case_paths(
                case,
                selected.as_ref(),
                &scripts,
                final_pattern,
                flow,
                depth,
            );
        }
        Some(())
    }

    /// The one word of `args` that is not a literal, if it is a variable whose
    /// value is known.
    fn known_word(&self, args: &[WordExpr], facts: &Facts) -> Option<(usize, String)> {
        let literal = |word: &WordExpr| {
            matches!(
                word,
                WordExpr::Literal { .. } | WordExpr::BracedLiteral { .. }
            )
        };
        let mut others = (args.iter().enumerate()).filter(|(_, word)| !literal(word));
        let (index, word) = others.next()?;
        let WordExpr::Variable { spelling, .. } = word else {
            return None;
        };
        let name = crate::naming::normalise_var_name(spelling);
        let value = facts.values.get(&*facts.place(name))?;
        let known = others.next().is_none() && !self.around.repeats && self.knows_values();
        known.then(|| (index, value.clone()))
    }

    fn case_list_scripts<'a>(
        &self,
        case: &tcl_registry::CaseListSpec,
        list: &'a crate::segmenter::CaseListClauses,
    ) -> Option<Vec<Option<CaseScript<'a>>>> {
        list.clauses
            .iter()
            .map(|(_, (text, token))| {
                if case.fallthrough_body == Some(text) {
                    Some(None)
                } else if token.kind == TokenType::Str
                    && !crate::carried::is_carried(token.span)
                    && self.map.token_text(*token) == text
                {
                    Some(Some(CaseScript::Text(
                        text,
                        token.span.start() + u32::from(token.content_offset),
                    )))
                } else {
                    None
                }
            })
            .collect()
    }

    fn case_paths(
        &mut self,
        case: &tcl_registry::CaseListSpec,
        selection: Option<&crate::value_transfer::LiteralSelection>,
        scripts: &[Option<CaseScript<'_>>],
        final_pattern: Option<&str>,
        flow: &mut Flow,
        depth: u32,
    ) {
        if let Some(selected) =
            selection.and_then(|selection| selected_case_body(selection, scripts.len()))
        {
            if let CaseSelection::Body(index) = selected
                && let Some(Some(script)) = scripts.get(index)
            {
                self.case_script(script, flow, depth);
            }
            return;
        }
        let Some(entry) = flow.normal.take() else {
            return;
        };
        let has_default = case.keyword_patterns_require_final
            && case.keyword_patterns.len() == 1
            && final_pattern.is_some_and(|pattern| case.keyword_patterns.contains(&pattern));
        flow.normal = (!has_default).then(|| entry.clone());
        let mut conditional = entry.conditional;
        for script in scripts.iter().flatten() {
            let mut path = Flow::continuing(entry.clone());
            path.set_conditional(true);
            self.case_script(script, &mut path, depth);
            conditional |= path.leaves();
            self.join(&mut flow.normal, path.normal);
            self.join_stopped(flow, path.stopped);
        }
        flow.set_conditional(conditional);
    }

    fn case_script(&mut self, script: &CaseScript<'_>, flow: &mut Flow, depth: u32) {
        match script {
            CaseScript::Word(word, base) => self.script_word(word, *base, flow, depth),
            CaseScript::Text(text, base) => self.script(text, *base, flow, depth + 1),
        }
    }

    fn try_scripts(
        &mut self,
        call: &ResolvedInvocation<'_, '_>,
        args: &[WordExpr],
        base: u32,
        flow: &mut Flow,
        depth: u32,
    ) -> Option<()> {
        use tcl_registry::registry::TryClauseKind;
        use tcl_registry::value_transfer::HandlerMatch;
        use tcl_registry::value_transfer::completion::{HandlerChain, HandlerLink};

        if call.semantics.lowering_hook != Some(LoweringHookId::Try) {
            return None;
        }
        let facts = flow.normal.as_ref()?;
        if facts.opaque || facts.dispatch_uncertain {
            return None;
        }
        let arguments = call.words.arguments();
        let literals: Vec<_> = (0..args.len())
            .map(|index| arguments.literal_at(index))
            .collect::<Option<_>>()?;
        let shape = self.registry.try_control_invocation(
            call.canonical_command,
            &literals,
            self.registry.own_surface_query(),
        )?;
        let (handlers, finally) = match shape.clauses.split_last() {
            Some((last, handlers)) if last.kind == TryClauseKind::Finally => {
                (handlers, Some(&args[last.body_index]))
            }
            _ => (shape.clauses.as_slice(), None),
        };
        let chain = HandlerChain::new(
            handlers.iter().filter_map(|clause| {
                Some(HandlerLink {
                    matches: match clause.kind {
                        TryClauseKind::On(_) => HandlerMatch::CompletionCode,
                        TryClauseKind::Trap => HandlerMatch::ErrorCodePrefix,
                        TryClauseKind::Finally => return None,
                    },
                    selector: literals[clause.selector_index?],
                    falls_through: clause.fallthrough,
                })
            }),
            tcl_syntax::number::Numbers::of_profile(self.registry.profile()),
        );
        let entered = flow.is_conditional();
        let (before, mut trapped) = (flow.normal.clone()?, false);
        let mut protected = Flow::default();
        std::mem::swap(&mut protected.normal, &mut flow.normal);
        let around = self.around;
        if (0..handlers.len()).any(|index| chain.takes(index, Code::Error)) {
            self.around.errors = self.around.errors.max(Errors::Handled);
        }
        self.script_word(&args[shape.body_index], base, &mut protected, depth);
        self.around = around;
        let mut handled = Flow::default();
        let escapes = self.analyser.lexer_config().escapes;
        for (code, facts) in completion_paths(protected) {
            let mut caught = false;
            // A `trap` fails on a code that is no list.
            let is_list = (facts.error_code.as_deref())
                .is_none_or(|code| tcl_syntax::list::split_list_in(code, escapes).is_ok());
            for (index, handler) in handlers.iter().enumerate() {
                if handler.kind == TryClauseKind::Trap && !is_list {
                    break;
                }
                let traps = (handler.kind == TryClauseKind::Trap)
                    .then(|| traps_code(&facts, literals[handler.selector_index?], escapes))
                    .flatten();
                trapped |= traps.is_some();
                if traps == Some(false) || code.is_some_and(|code| chain.misses(index, code)) {
                    continue;
                }
                let mut path = Flow::continuing(Facts {
                    error_code: None,
                    ..facts.clone()
                });
                path.set_conditional(true);
                self.bind_name_lists(call, handler.variable_list_index, &mut path, true);
                let owner = &handlers[chain.owner(index)];
                self.script_word(&args[owner.body_index], base, &mut path, depth);
                self.join(&mut handled.normal, path.normal);
                self.join_stopped(&mut handled, path.stopped);
                if traps == Some(true) || code.is_some_and(|code| chain.takes(index, code)) {
                    caught = true;
                    break;
                }
            }
            if !caught {
                self.join_completion(&mut handled, code, Some(facts));
            }
        }
        if trapped {
            self.note_bound(&before, &handled);
        }
        for (code, facts) in completion_paths(handled) {
            let mut path = Flow::continuing(facts);
            path.set_conditional(entered);
            if let Some(word) = finally {
                self.script_word(word, base, &mut path, depth);
            }
            self.join_completion(flow, code, path.normal);
            self.join_stopped(flow, path.stopped);
        }
        flow.set_conditional(entered || flow.leaves());
        Some(())
    }

    /// Adds to [`ReadOrder::settled`] the places that some path of `after` bound.
    fn note_bound(&mut self, before: &Facts, after: &Flow) {
        let is_bound = |fact| matches!(fact, Existence::Bound(_));
        let paths = (after.normal.iter()).chain(after.stopped.iter().map(|(_, facts)| facts));
        let bound: Vec<_> = paths
            .flat_map(|facts| &facts.places)
            .filter(|&(name, &fact)| is_bound(fact) && !is_bound(self.at(before, name)))
            .map(|(name, _)| name.clone())
            .collect();
        self.order.settled.extend(bound);
    }

    /// Runs the body of `dict with` or `dict update`, which finds a variable for
    /// what the dictionary holds, where that is known.
    fn dictionary_body(
        &mut self,
        call: &ResolvedInvocation<'_, '_>,
        args: &[WordExpr],
        base: u32,
        flow: &mut Flow,
        depth: u32,
    ) -> Option<()> {
        use crate::value_transfer::{DictBinder, dict_body, dict_body_operand};

        let (body, operands) = args.split_last()?;
        let words = call.words.arguments();
        let mut texts: Vec<String> = (0..operands.len())
            .map(|index| words.literal_at(index).map(str::to_owned))
            .collect::<Option<_>>()?;
        let (text, _) = source_literal_word(body, base)?;
        texts.push(text.to_owned());
        let head = call.canonical_command;
        let dictionary = &texts[dict_body_operand(self.registry, head, &texts)?];
        let facts = flow.normal.as_mut()?;
        // Another pass of a loop may find another dictionary.
        if self.around.repeats || !self.knows_values() {
            return None;
        }
        let dictionary = facts.place(dictionary).into_owned();
        let value = facts.values.get(&dictionary)?;
        for binder in dict_body(self.registry, head, &texts, value)? {
            match binder {
                DictBinder::Key { name, .. } => {
                    facts.write(&name, Existence::Bound(BindingKind::Either));
                }
                DictBinder::Variable {
                    variable,
                    bound: true,
                } => facts.write(&texts[variable], Existence::Bound(BindingKind::Either)),
                DictBinder::Variable { variable, .. } => {
                    facts.unbind(&texts[variable], self.removed());
                }
            }
        }
        self.script_word(body, base, flow, depth);
        // The variables go back into the dictionary.
        let stopped = flow.stopped.iter_mut().map(|(_, facts)| facts);
        for facts in flow.normal.iter_mut().chain(stopped) {
            facts.values.remove(&dictionary);
        }
        Some(())
    }

    /// A call of a command that the document only declares.
    fn declared_command(&self, name: &str, words: &[InvocationWord<'_>], flow: &mut Flow) {
        let name = name.trim_start_matches(':');
        let surface = self.analyser.command_surface(self.registry);
        let written = (surface.named_writes(name, words.len())).and_then(|indices| {
            let names = indices.into_iter().map(|index| words[index].literal());
            names.collect::<Option<Vec<_>>>()
        });
        let Some(written) = written else {
            // It can write caller places or run a body that this walk cannot model.
            self.unknown_script(flow);
            return;
        };
        let failed = flow.normal.clone();
        self.join_completion(flow, None, failed);
        for name in written {
            if let Some(facts) = flow.normal.as_mut() {
                facts.write(name, Existence::Pending);
            }
        }
    }

    /// A call of `name`, a procedure of the document.
    fn defined_command(&self, name: &str, words: &[InvocationWord<'_>], at: u32, flow: &mut Flow) {
        let written = self.guards.written_by_call(name, at);
        self.may_write(written, flow);
        let removed = self.removed();
        for name in self.guards.unset_by_call(name, at) {
            if let Some(facts) = flow.normal.as_mut() {
                facts.unbind(&name, removed);
                let place = facts.place(&name).into_owned();
                facts.unset_by_call.insert(place);
            }
        }
        if !self.guards.procedure_reaches_caller(name, at) {
            return;
        }
        let given: Option<Vec<&str>> = words.iter().map(|word| word.literal()).collect();
        let reached = given.and_then(|given| self.guards.names_reached(name, at, &given));
        match (reached, flow.normal.as_mut()) {
            (Some(names), Some(facts)) => {
                for name in &names {
                    facts.write(name, Existence::Pending);
                }
            }
            _ => self.unknown_script(flow),
        }
    }

    /// A call whose head is computed, or names a command that the document may
    /// have replaced.
    fn replaced_command(
        &self,
        head: &WordExpr,
        words: &[InvocationWord<'_>],
        base: u32,
        flow: &mut Flow,
    ) {
        let word = crate::registry_invocation::invocation_word(head);
        let at = head.source().span.start() + base;
        match word.literal() {
            None => {
                self.may_write(self.defined.writes.clone().0, flow);
                Self::may_write_given(words, flow);
            }
            Some(name) if self.guards.defines(name, at) => {
                self.defined_command(name, words, at, flow);
            }
            Some(_) => {}
        }
    }

    /// A command the document doesn't define may write each variable it is given
    /// the name of.
    fn may_write_given(words: &[InvocationWord<'_>], flow: &mut Flow) {
        let Some(facts) = flow.normal.as_mut() else {
            return;
        };
        for name in words.iter().filter_map(|word| word.literal()) {
            if tcl_syntax::naming::is_bare_var_name(name) {
                facts.write(name, Existence::Pending);
            }
        }
    }

    fn unknown_command(&self, flow: &mut Flow) {
        if let Some(facts) = flow.normal.as_mut() {
            facts.dispatch_uncertain = true;
        }
        let failed = flow.normal.clone();
        self.join_completion(flow, None, failed);
    }

    fn clauses(
        &mut self,
        call: &ResolvedInvocation<'_, '_>,
        plan: &ClausePlan,
        args: &[WordExpr],
        tokens: InvocationTokens<'_>,
        flow: &mut Flow,
        depth: u32,
    ) {
        let passes = self.list_loop_passes(call, plan);
        let before = passes.filter(|passes| EACH_PASS.contains(passes));
        let before = before.and_then(|passes| Some((passes, flow.normal.clone()?)));
        let codes: Vec<_> = flow.stopped.iter().map(|(code, _)| *code).collect();
        self.clauses_once(call, (plan, passes), args, tokens, flow, depth);
        let Some((passes, before)) = before.filter(|_| flow.normal.is_some()) else {
            return;
        };
        let body = (args, tokens.base());
        let Some(exact) = self.each_pass((call, plan), body, passes, before, flow, depth) else {
            return;
        };
        if let (Some(facts), Some(exact)) = (&mut flow.normal, &exact.normal) {
            self.settle(facts, exact);
        }
        // Of a code that already ended another path, the loop's is not known.
        for (code, exact) in exact
            .stopped
            .iter()
            .filter(|(code, _)| !codes.contains(code))
        {
            let mut stopped = flow.stopped.iter_mut();
            if let Some((_, facts)) = stopped.find(|(known, _)| known == code) {
                self.settle(facts, exact);
            }
        }
    }

    /// Runs the clauses of `call`, a loop's body once.
    fn clauses_once(
        &mut self,
        call: &ResolvedInvocation<'_, '_>,
        (plan, list_passes): (&ClausePlan, Option<usize>),
        args: &[WordExpr],
        tokens: InvocationTokens<'_>,
        flow: &mut Flow,
        depth: u32,
    ) {
        let base = tokens.base();
        let list_loop_runs = list_passes.map(|passes| passes > 0);
        let mut alternative = None;
        let mut loop_condition = Condition::default();
        let mut loop_next = None;
        let entered = flow.is_conditional();
        let mut leaves = false;
        // Whether the first run is known to have passed over each clause so far.
        let mut passed_over = true;
        for clause in &plan.clauses {
            Self::widen_conditional_bindings(call, clause, flow);
            let expression = clause
                .operand(ArgRole::Expr)
                .and_then(|index| args.get(index));
            let condition = expression.map_or_else(Condition::default, |word| {
                self.expression(word, base, flow, depth)
            });
            let Some(word) = clause
                .operand(ArgRole::Body)
                .and_then(|index| args.get(index))
            else {
                if expression.is_some() {
                    loop_condition = condition;
                }
                continue;
            };
            if clause.timing == ClauseTiming::LoopFixture(tcl_registry::LoopPhase::Next) {
                loop_next = Some(word);
                continue;
            }
            let truth = condition.truth.or(loop_condition.truth);
            // Outside a loop the first time is the only one.
            let first_truth = condition.first.filter(|_| !self.around.repeats);
            if truth == Some(false)
                || (clause.timing == ClauseTiming::PerIteration && list_loop_runs == Some(false))
            {
                continue;
            }
            let Some(mut body) = flow.normal.clone().map(Flow::continuing) else {
                break;
            };
            if clause.timing == ClauseTiming::PerIteration {
                let runs = list_loop_runs == Some(true) || loop_condition.at_first() == Some(true);
                self.enter_pass((call, plan), &loop_condition, &mut body);
                body.set_conditional(entered || !runs);
            } else if clause.timing == ClauseTiming::Selected {
                let known = condition.at_first();
                Self::assume(&mut body.normal, &condition, true);
                let certain = passed_over && (clause.is_default || known == Some(true));
                body.set_steady(certain || condition.steady, entered);
                body.set_conditional(entered || !certain);
                passed_over &= known == Some(false);
                Self::assume(&mut flow.normal, &condition, false);
                flow.set_conditional(entered);
                self.bind_name_lists(call, clause.operands(ArgRole::LoopVarList), &mut body, true);
            }
            self.clause_body(clause.timing, (word, base), &mut body, depth);
            if clause.timing == ClauseTiming::PerIteration {
                let passes = (truth == Some(true), list_passes == Some(1));
                self.finish_pass((call, tokens), (word, loop_next), passes, &mut body, depth);
                body.leave_loop(flow.normal.as_ref());
            }
            leaves |= clause.timing != ClauseTiming::Protected && body.leaves();
            match clause.timing {
                ClauseTiming::Protected => {
                    if call.semantics.lowering_hook == Some(LoweringHookId::Catch) {
                        self.caught = CaughtEnd::of(&body).map(|end| (depth, end));
                    }
                    self.observe_completion(&mut body);
                    flow.normal = body.normal;
                }
                ClauseTiming::Selected => {
                    if first_truth != Some(false) {
                        self.join(&mut alternative, body.normal);
                        self.join_stopped(flow, body.stopped);
                    }
                    if clause.is_default || condition.truth.or(first_truth) == Some(true) {
                        flow.normal = None;
                        break;
                    }
                }
                ClauseTiming::PerIteration => {
                    if list_loop_runs == Some(true) || truth == Some(true) {
                        flow.normal = body.normal;
                    } else {
                        let assume =
                            self.takes_a_pass((call, plan, args), flow, &loop_condition, depth);
                        self.join_pass(&mut flow.normal, body.normal, &loop_condition, assume);
                    }
                    self.join_stopped(flow, body.stopped);
                }
                _ => {
                    flow.normal = body.normal;
                    self.join_stopped(flow, body.stopped);
                }
            }
        }
        self.join(&mut flow.normal, alternative);
        flow.set_conditional(entered || leaves);
    }

    /// Reads a loop over a literal list again, pass by pass, for what it leaves
    /// bound or unset, where `read` leaves that in doubt. The reads in its body
    /// are not reported again.
    fn each_pass(
        &mut self,
        (call, plan): (&ResolvedInvocation<'_, '_>, &ClausePlan),
        (args, base): (&[WordExpr], u32),
        passes: usize,
        mut before: Facts,
        read: &Flow,
        depth: u32,
    ) -> Option<Flow> {
        let in_doubt = |fact: &Existence| !matches!(fact, Existence::Bound(_));
        let body = (plan.clauses.iter())
            .filter(|clause| clause.timing == ClauseTiming::PerIteration)
            .find_map(|clause| args.get(clause.operand(ArgRole::Body)?));
        let mut paths = (read.normal.iter()).chain(read.stopped.iter().map(|(_, facts)| facts));
        let word = body.filter(|_| paths.any(|facts| facts.places.values().any(in_doubt)))?;
        let length = source_literal_word(word, base).map_or(0, |(text, _)| text.len());
        let budget = length.saturating_mul(passes);
        let places = before.places.len().saturating_mul(passes);
        let too_much = budget > MOST_PASS_TEXT || places > MOST_PASS_PLACES;
        if length == 0 || too_much || !self.complete {
            return None;
        }
        let values = self.values_of_passes(call, plan, passes)?;
        if self.around.repeats {
            // They may be those of another pass of the loop around.
            before.values.clear();
            before.pass.values.clear();
        }
        let kept = (self.around, self.work_left, self.order.log.len());
        let reported = std::mem::take(self.first);
        let caught = self.caught.take();
        self.around.one_pass = true;
        self.around.repeats = false;
        let allowed = budget.saturating_mul(4);
        let allowed = if kept.0.one_pass {
            allowed.min(kept.1)
        } else {
            allowed
        };
        self.work_left = allowed;
        let mut flow = Flow::default();
        let (mut normal, mut left) = (Some(before), None);
        for values in values {
            let Some(before) = normal.take() else { break };
            let mut pass = Flow::continuing(before);
            self.bind_loop_names(call, &mut pass);
            if let Some(facts) = pass.normal.as_mut() {
                for (name, value) in values {
                    let place = facts.place(&name).into_owned();
                    facts.values.insert(place, value);
                }
            }
            self.script_word(word, base, &mut pass, depth);
            let continuing = Self::take_completion(&mut pass, Code::Continue);
            self.join(&mut pass.normal, continuing);
            let breaking = Self::take_completion(&mut pass, Code::Break);
            self.join(&mut left, breaking);
            self.join_stopped(&mut flow, pass.stopped);
            normal = pass.normal;
        }
        self.join(&mut normal, left);
        flow.normal = normal;
        let complete = std::mem::replace(&mut self.complete, true);
        let used = if kept.0.one_pass {
            allowed - self.work_left
        } else {
            0
        };
        (self.around, self.work_left) = (kept.0, kept.1 - used);
        self.order.log.truncate(kept.2);
        *self.first = reported;
        self.caught = caught;
        complete.then_some(flow)
    }

    /// Takes over the places that `exact` knows to be bound or unset.
    fn settle(&mut self, facts: &mut Facts, exact: &Facts) {
        let names: FxHashSet<_> = facts.places.keys().chain(exact.places.keys()).collect();
        let settled: Vec<_> = (names.into_iter())
            .map(|name| (name.clone(), self.at(facts, name), self.at(exact, name)))
            .filter(|(_, fact, exact)| {
                let known = matches!(exact, Existence::Bound(_) | Existence::Unbound);
                known
                    && matches!(
                        fact,
                        Existence::Pending | Existence::MayBound | Existence::Unbound
                    )
            })
            .collect();
        for (name, _, exact) in settled {
            if matches!(exact, Existence::Bound(_)) {
                facts.offered.remove(&name);
                self.order.settled.insert(name.clone());
            }
            facts.places.insert(name, exact);
        }
    }

    /// What the variables of a loop over literal lists hold on each pass.
    fn values_of_passes(
        &self,
        call: &ResolvedInvocation<'_, '_>,
        plan: &ClausePlan,
        passes: usize,
    ) -> Option<Vec<Vec<(String, String)>>> {
        let words = call.words.arguments();
        let escapes = self.analyser.lexer_config().escapes;
        let list = |index| tcl_syntax::list::split_list_in(words.literal_at(index)?, escapes).ok();
        let mut found = vec![Vec::new(); passes];
        for clause in &plan.clauses {
            let (Some(names), Some(values)) = (
                clause.operand(ArgRole::LoopVarList),
                clause.operand(ArgRole::Value),
            ) else {
                continue;
            };
            let holds_keys = self.takes_dictionary(call, values);
            let (names, values) = (list(names)?, list(values)?);
            let keys: FxHashSet<_> = values.iter().step_by(2).collect();
            // A key that a dictionary holds twice has one pass.
            if holds_keys && keys.len() * 2 != values.len() {
                return None;
            }
            for (pass, found) in found.iter_mut().enumerate() {
                for (nth, name) in names.iter().enumerate() {
                    let value = values.get(pass * names.len() + nth);
                    let value = value.map_or_else(String::new, |value| value.clone().into_owned());
                    found.push((name.clone().into_owned(), value));
                }
            }
        }
        Some(found)
    }

    /// Whether the loop `call` takes its operand `values` as a dictionary.
    fn takes_dictionary(&self, call: &ResolvedInvocation<'_, '_>, values: usize) -> bool {
        let first = call.words.arguments().literal_at(0).unwrap_or_default();
        self.registry
            .arg_type_hint(call.canonical_command, &[first], values)
            .is_some_and(|hint| hint.expected == Some(tcl_registry::TclType::Dict))
    }

    fn clause_body(
        &mut self,
        timing: ClauseTiming,
        (word, base): (&WordExpr, u32),
        body: &mut Flow,
        depth: u32,
    ) {
        let around = self.around;
        if timing == ClauseTiming::Protected {
            self.around.errors = Errors::Caught;
        }
        self.around.repeats |= timing == ClauseTiming::PerIteration;
        self.script_word(word, base, body, depth);
        self.around = around;
    }

    /// Runs what follows one pass over a loop's `body`: its `next` script,
    /// and the paths its `continue` and `break` take.
    fn finish_pass(
        &mut self,
        (call, tokens): (&ResolvedInvocation<'_, '_>, InvocationTokens<'_>),
        (word, next): (&WordExpr, Option<&WordExpr>),
        (endless, once): (bool, bool),
        body: &mut Flow,
        depth: u32,
    ) {
        let continuing = Self::take_completion(body, Code::Continue);
        let only_continues =
            continuing.is_some() && body.normal.is_none() && body.stopped.is_empty();
        self.join(&mut body.normal, continuing);
        if let Some(next) = next {
            self.script_word(next, tokens.base(), body, depth);
        }
        let mut breaking = Self::take_completion(body, Code::Break);
        // A repeating-loop proof needs the same continuation on every iteration.
        if only_continues
            && next.is_none()
            && endless
            && self.proves_repetition(call, tokens, word, body)
        {
            body.normal = None;
        }
        // A pass before the one that breaks is taken to have run, unless the
        // first may break.
        let first_breaks = |facts: &Facts| !facts.conditional || facts.pass.steady;
        if !once
            && self.around.bracket != Some(depth)
            && !breaking.as_ref().is_some_and(first_breaks)
        {
            self.assume_a_pass_ran(&mut breaking, body.normal.as_ref());
        }
        self.join(&mut body.normal, breaking);
    }

    /// Whether a loop that may run is taken to. One that is a command
    /// substitution's own command is not, as a nested write that may not
    /// happen leaves its name unset.
    fn takes_a_pass(
        &self,
        (call, plan, args): (&ResolvedInvocation<'_, '_>, &ClausePlan, &[WordExpr]),
        flow: &Flow,
        condition: &Condition,
        depth: u32,
    ) -> bool {
        self.around.bracket != Some(depth)
            && condition.first != Some(false)
            && !self.iterates_nothing(call, plan, args, flow.normal.as_ref())
    }

    /// Joins the paths that skip a loop with what a pass over its body leaves.
    fn join_pass(
        &mut self,
        skipped: &mut Option<Facts>,
        pass: Option<Facts>,
        condition: &Condition,
        assume_a_pass: bool,
    ) {
        if assume_a_pass {
            self.assume_a_pass_ran(skipped, pass.as_ref());
        }
        self.refine_existence(skipped, &condition.edges.on_false);
        self.join(skipped, pass);
    }

    /// A loop that may run is taken to run, as for a loop in the CFG
    /// ([`super::super::helpers::UndefSuppression::after_loop_defined`]): a
    /// place each pass binds leaves no warning on the route that skips it.
    fn assume_a_pass_ran(&self, skipped: &mut Option<Facts>, pass: Option<&Facts>) {
        let (Some(skipped), Some(pass)) = (skipped.as_mut(), pass) else {
            return;
        };
        for (name, fact) in &pass.places {
            if matches!(fact, Existence::Bound(_))
                && matches!(
                    self.at(skipped, name),
                    Existence::Unbound | Existence::MayBound
                )
            {
                skipped.places.insert(name.clone(), Existence::Pending);
            }
        }
    }

    fn widen_conditional_bindings(
        call: &ResolvedInvocation<'_, '_>,
        clause: &tcl_registry::clause_grammar::ResolvedClause,
        flow: &mut Flow,
    ) {
        let always = clause.timing == ClauseTiming::Always;
        let Some(facts) = flow.normal.as_mut().filter(|_| always) else {
            return;
        };
        for (index, slot) in &clause.operands {
            if !slot.conditional_binding {
                continue;
            }
            if let Some(name) = call.words.arguments().literal_at(*index)
                && tcl_syntax::naming::is_bare_var_name(name)
            {
                facts.write(name, Existence::Pending);
            } else {
                facts.widen_places();
            }
        }
    }

    fn proves_repetition(
        &self,
        call: &ResolvedInvocation<'_, '_>,
        tokens: InvocationTokens<'_>,
        word: &WordExpr,
        body: &Flow,
    ) -> bool {
        let InvocationTokens::Script(tokens) = tokens else {
            return false;
        };
        !self.may_have_trace
            && body
                .normal
                .as_ref()
                .is_some_and(|facts| !facts.opaque && !facts.dispatch_uncertain)
            && self.is_direct_continuation(word)
            && self.loop_is_lexically_infinite(call, tokens)
    }

    fn is_direct_continuation(&self, word: &WordExpr) -> bool {
        let Some((text, start)) = source_literal_word(word, 0) else {
            return false;
        };
        let config = self.analyser.lexer_config();
        let commands = segment_commands_with_offset_and_config(text, start, config);
        let [command] = commands.as_slice() else {
            return false;
        };
        let map = map_of(self.map, text, start);
        let tokens = CommandTokens::from_segmented(&map, config, command);
        let [head] = tokens.word_exprs.as_slice() else {
            return false;
        };
        resolved_head(self.analyser, head, 0)
            .filter(|target| {
                !is_declared_head(self.declared_heads, self.execution_namespace, target)
            })
            .and_then(|target| self.registry.get(&target))
            .is_some_and(|spec| spec.traits.contains(Traits::CONTINUES_LOOP))
    }

    fn loop_is_lexically_infinite(
        &self,
        call: &ResolvedInvocation<'_, '_>,
        tokens: &[Token],
    ) -> bool {
        let words = call.words.arguments();
        if words.exact_argv_len() != Some(tokens.len()) {
            return false;
        }
        let Some(args) = (0..tokens.len())
            .map(|index| words.literal_at(index).map(str::to_owned))
            .collect::<Option<Vec<_>>>()
        else {
            return false;
        };
        let surface = tcl_registry::model::DocumentCommandSurface::new(self.registry, None);
        loop_termination_candidate(
            call.canonical_command,
            &args,
            tokens,
            Some(&surface),
            self.analyser.lexer_config(),
            &self.analyser.grammar(),
        )
        .is_some_and(|candidate| candidate.is_lexically_infinite())
    }

    fn unplanned_invocation(
        &mut self,
        call: &ResolvedInvocation<'_, '_>,
        args: &[WordExpr],
        base: u32,
        flow: &mut Flow,
        depth: u32,
    ) -> bool {
        let args_ref: Vec<_> = (0..args.len())
            .map(|index| call.words.arguments().literal_at(index).unwrap_or_default())
            .collect();
        let frame_script = self
            .registry
            .frame_effect(call.canonical_command)
            .and_then(|effect| effect.current_frame_script_start(&args_ref, self.registry))
            .and_then(|start| args.get(start..));
        if let Some(body) = frame_script {
            match body {
                [word] => self.script_word(word, base, flow, depth),
                [] => {}
                _ => self.unknown_script(flow),
            }
        }
        let surface = tcl_registry::model::DocumentCommandSurface::new(self.registry, None);
        for index in crate::ir_helpers::in_frame_expression_arg_indices(
            call.canonical_command,
            &args_ref,
            &surface,
        ) {
            if let Some(word) = args.get(index) {
                self.expression(word, base, flow, depth);
            }
        }
        // An immediate caller body can bind names without exposing a body plan.
        frame_script.is_none()
            && call.semantics.body_kind == BodyKind::Plain
            && call
                .semantics
                .body_interpreter
                .resolve(call.words.arguments())
                == InterpreterScope::Current
            && self
                .registry
                .may_have_arg_role(call.canonical_command, ArgRole::Body)
            && call.arg_roles().is_some_and(|roles| {
                roles.into_iter().any(|(index, role)| {
                    role == ArgRole::Body
                        && self.registry.script_timing(
                            call.canonical_command,
                            &args_ref,
                            index,
                            self.registry.own_surface_query(),
                        ) == Some(ScriptTiming::SameInvocation)
                })
            })
    }

    /// Whether `call` runs a script in this interpreter at once, and never in
    /// the frame it is called in.
    fn runs_in_another_frame(&self, call: &ResolvedInvocation<'_, '_>) -> bool {
        let words = call.words.arguments();
        let texts: Vec<_> = (0..words.len())
            .map(|index| words.literal_at(index).unwrap_or_default())
            .collect();
        let head = call.canonical_command;
        let traits = call.semantics.traits;
        let shared = call.semantics.body_kind != BodyKind::Plain
            && traits.contains(Traits::EVALUATES_CODE | Traits::SCRIPT_CONCATENATES_ARGS)
            && !traits.contains(Traits::DEFERS_BODY)
            && (self.registry.frame_effect(head))
                .is_none_or(|effect| effect.resolve_in(&texts, self.registry).0.is_global_frame());
        let lambda = || {
            let roles = call.arg_roles().unwrap_or_default();
            roles
                .iter()
                .any(|(_, role)| *role == ArgRole::LambdaLiteral)
        };
        call.semantics.body_interpreter.resolve(words) == InterpreterScope::Current
            && (shared || lambda())
    }

    /// Runs what `args` hold of a script for the global frame, a namespace or an
    /// anonymous procedure. Of another frame, only the names it writes there
    /// matter.
    fn other_frame_script(
        &mut self,
        call: &ResolvedInvocation<'_, '_>,
        (head, args): (&WordExpr, &[WordExpr]),
        base: u32,
        flow: &mut Flow,
        depth: u32,
    ) {
        let words = call.words.arguments();
        let texts: Vec<_> = (0..args.len())
            .map(|index| words.literal_at(index).unwrap_or_default())
            .collect();
        let Some(facts) = flow.normal.as_ref() else {
            return;
        };
        let namespace = (self.guards).namespace_run_in(
            self.execution_namespace,
            call.canonical_command,
            &texts,
        );
        let bodies = call.arg_roles().unwrap_or_default().into_iter();
        let bodies: Vec<_> = bodies.filter(|(_, role)| *role == ArgRole::Body).collect();
        for &(index, _) in &bodies {
            if let Some((text, start)) = args
                .get(index)
                .and_then(|word| source_literal_word(word, base))
            {
                self.note_definitions_in(text, start, depth);
            }
        }
        if let [(index, _)] = bodies.as_slice()
            && index + 1 == args.len()
            && &*namespace == "::"
            && facts.links.in_root_frame()
        {
            let around = self.around;
            self.around.names_frame = true;
            self.script_word(&args[*index], base, flow, depth);
            self.around = around;
            return;
        }
        if bodies.iter().any(|(index, _)| index + 1 < args.len()) {
            // The words make the script between them.
            self.unknown_script(flow);
            return;
        }
        let command = whole_span(&self.analyser.source, (head, args), base);
        let written = self.guards.written_by_command(command, &namespace);
        // What was unset, and the script may leave so.
        let left: Vec<String> = match bodies.as_slice() {
            [(index, _)]
                if facts.links.in_root_frame()
                    && facts.is_certain()
                    && self.guards.shows_its_writes(command) =>
            {
                let left = |name: &&String| {
                    let place = facts.place(name);
                    self.at(facts, &place) == Existence::Unbound
                        && (self.guards).may_leave(
                            self.fu,
                            texts[*index],
                            (true, &namespace),
                            (command, name),
                        )
                };
                written.iter().flatten().filter(left).cloned().collect()
            }
            _ => Vec::new(),
        };
        // What was not known to be unset, and the script unsets.
        let unset: Vec<String> = match bodies.as_slice() {
            [(index, _)]
                if self.guards.shows_its_writes(command)
                    && (self.guards.script_leaves(texts[*index], command.start(), 0)).is_none() =>
            {
                let unset = |name: &&String| {
                    let script = format!("set {name} 1\n{}", texts[*index]);
                    let run = (true, &*namespace);
                    tcl_syntax::naming::is_qualified(name.as_bytes())
                        && (self.guards).may_leave(self.fu, &script, run, (command, name))
                };
                let names = written.iter().flatten().filter(unset);
                names.filter(|name| !left.contains(name)).cloned().collect()
            }
            _ => Vec::new(),
        };
        self.may_write(written, flow);
        let removed = self.removed();
        if let Some(facts) = flow.normal.as_mut() {
            for name in left {
                facts.write(&name, Existence::MayBound);
            }
            for name in unset {
                facts.unbind(&name, removed);
            }
        }
    }

    /// Any of `names` may be written, or any at all where they are not known.
    fn may_write(&self, names: Option<FxHashSet<String>>, flow: &mut Flow) {
        let Some(names) = names else {
            self.unknown_script(flow);
            return;
        };
        if let Some(facts) = flow.normal.as_mut() {
            for name in names {
                facts.write(&name, Existence::Pending);
            }
        }
    }

    /// Whether a list loop walks a variable last set to an empty list.
    fn iterates_nothing(
        &self,
        call: &ResolvedInvocation<'_, '_>,
        plan: &tcl_registry::ClausePlan,
        args: &[WordExpr],
        facts: Option<&Facts>,
    ) -> bool {
        let Some(facts) = facts else {
            return false;
        };
        let mut lists = plan
            .clauses
            .iter()
            .filter(|clause| clause.timing == ClauseTiming::PerIteration)
            .filter_map(|clause| {
                clause.operand(ArgRole::LoopVarList)?;
                clause.operand(ArgRole::Value)
            })
            .peekable();
        lists.peek().is_some()
            && self.knows_values()
            && lists.all(|list| {
                let text = call.words.arguments().literal_at(list).or_else(|| {
                    let WordExpr::Variable { spelling, .. } = args.get(list)? else {
                        return None;
                    };
                    let name = crate::naming::normalise_var_name(spelling);
                    facts.values.get(&*facts.place(name)).map(String::as_str)
                });
                text.is_some_and(|text| text.trim().is_empty())
            })
    }

    fn list_loop_passes(
        &self,
        call: &ResolvedInvocation<'_, '_>,
        plan: &tcl_registry::ClausePlan,
    ) -> Option<usize> {
        let words = call.words.arguments();
        let escapes = self.analyser.lexer_config().escapes;
        let mut groups = plan
            .clauses
            .iter()
            .filter(|clause| clause.timing == ClauseTiming::PerIteration)
            .filter_map(|clause| {
                Some((
                    clause.operand(ArgRole::LoopVarList)?,
                    clause.operand(ArgRole::Value)?,
                ))
            })
            .peekable();
        groups.peek()?;
        groups.try_fold(0, |passes: usize, (names, values)| {
            let dict_header = self.takes_dictionary(call, values);
            let values =
                tcl_syntax::list::split_list_in(words.literal_at(values)?, escapes).ok()?;
            if dict_header && !values.len().is_multiple_of(2) {
                return None;
            }
            let Some(names) = words.literal_at(names) else {
                // An empty value list adds no iterations even with computed names.
                return values.is_empty().then_some(passes);
            };
            let names = tcl_syntax::list::split_list_in(names, escapes).ok()?;
            if names.is_empty() || (dict_header && names.len() != 2) {
                return None;
            }
            Some(passes.max(values.len().div_ceil(names.len())))
        })
    }

    fn bind_loop_names(&self, call: &ResolvedInvocation<'_, '_>, flow: &mut Flow) {
        let words = call.words.arguments();
        let Some(indices) = self.registry.arg_indices_for_role_words(
            call.canonical_command,
            words,
            ArgRole::LoopVarList,
        ) else {
            return;
        };
        self.bind_name_lists(call, indices, flow, false);
    }

    /// Starts a pass of a loop, and notes what its variables hold on the first.
    fn enter_pass(
        &self,
        (call, plan): (&ResolvedInvocation<'_, '_>, &ClausePlan),
        condition: &Condition,
        flow: &mut Flow,
    ) {
        Self::assume(&mut flow.normal, condition, true);
        self.bind_loop_names(call, flow);
        let Some(facts) = flow.normal.as_mut() else {
            return;
        };
        facts.pass.steady = false;
        let words = call.words.arguments();
        let escapes = self.analyser.lexer_config().escapes;
        let list = |index: Option<usize>| {
            let text = words.literal_at(index?)?;
            tcl_syntax::list::split_list_in(text, escapes).ok()
        };
        for clause in &plan.clauses {
            if clause.timing == ClauseTiming::PerIteration
                && let Some(names) = list(clause.operand(ArgRole::LoopVarList))
                && let Some(values) = list(clause.operand(ArgRole::Value))
            {
                let known = names.iter().zip(values);
                let known =
                    known.map(|(name, value)| (facts.place(name).into_owned(), value.into_owned()));
                let known: Vec<_> = known.collect();
                facts.pass.values.extend(known);
            }
        }
    }

    fn bind_name_lists(
        &self,
        call: &ResolvedInvocation<'_, '_>,
        indices: impl IntoIterator<Item = usize>,
        flow: &mut Flow,
        skip_empty: bool,
    ) {
        let Some(facts) = flow.normal.as_mut() else {
            return;
        };
        let words = call.words.arguments();
        for index in indices {
            let names = words.literal_at(index).and_then(|names| {
                tcl_syntax::list::split_list_in(names, self.analyser.lexer_config().escapes).ok()
            });
            let Some(names) = names else {
                facts.widen_places();
                continue;
            };
            for name in names
                .into_iter()
                .filter(|name| !skip_empty || !name.is_empty())
            {
                facts.write(&name, Existence::Bound(BindingKind::Either));
            }
        }
    }

    fn read_named_operands<'a>(
        &mut self,
        call: &ResolvedInvocation<'_, '_>,
        args: &[WordExpr],
        base: u32,
        flow: &mut Flow,
        names: impl Iterator<Item = (&'a str, ArgRole)>,
    ) {
        let mut names = names.peekable();
        if names.peek().is_none() {
            return;
        }
        let words = call.words.arguments();
        let roles = call.arg_roles().unwrap_or_default();
        for (name, role) in names {
            let matches_name = |&index: &usize| words.literal_at(index) == Some(name);
            let index = roles
                .iter()
                .filter_map(|&(index, found)| (found == role).then_some(index))
                .find(matches_name)
                .or_else(|| (0..args.len()).find(matches_name));
            if index.is_some_and(|index| self.is_two_way_option(call, &roles, index)) {
                continue;
            }
            if let Some(word) = index.and_then(|index| args.get(index)) {
                self.read(flow, name, absolute_span(word.source().span, base));
            }
        }
    }

    /// Whether the variable at `index` is an option's (`-textvariable x`) that
    /// the command reads and writes: it sets one that is absent.
    fn is_two_way_option(
        &self,
        call: &ResolvedInvocation<'_, '_>,
        roles: &[(usize, ArgRole)],
        index: usize,
    ) -> bool {
        let words = call.words.arguments();
        let texts: Vec<_> = (0..words.len())
            .map(|index| words.literal_at(index).unwrap_or_default())
            .collect();
        let surface = self.registry.own_surface_query();
        let scope =
            (self.registry).option_variable_scope(call.canonical_command, &texts, index, surface);
        scope.is_some()
            && [ArgRole::VarRead, ArgRole::VarWrite]
                .iter()
                .all(|&role| roles.contains(&(index, role)))
    }

    fn unbind_error(&self, call: &ResolvedInvocation<'_, '_>, flow: &Flow) -> Option<Facts> {
        use tcl_registry::value_transfer::{
            Budget, CompletionOutcome, EvalAnswer, LiteralInputs, OperandId, StoreOutcome,
        };

        let facts = flow
            .normal
            .as_ref()
            .filter(|facts| !facts.dispatch_uncertain && !facts.opaque)?;
        // The ordered facts track spellings. Qualified names may refer to a
        // cell written under a different spelling, so they cannot prove an error.
        let qualified = |name: &str| {
            let base = crate::naming::split_element_ref(name).map_or(name, |(base, _)| base);
            tcl_syntax::naming::is_qualified(base.as_bytes())
        };
        if facts.places.keys().any(|name| qualified(name)) {
            return None;
        }
        let args = call.words.arguments();
        let texts = (0..args.exact_argv_len()?)
            .map(|index| args.literal_at(index))
            .collect::<Option<Vec<_>>>()?;
        let mut inputs = LiteralInputs::new(
            call.canonical_command,
            None,
            &texts,
            self.registry.profile(),
        );
        for (index, role) in call.arg_roles()? {
            if role == ArgRole::VarWrite {
                let name = texts.get(index)?;
                if qualified(name) {
                    return None;
                }
                inputs = inputs
                    .with_role(OperandId(index), role)
                    .with_existence(name, self.at(facts, name));
            }
        }
        let semantics = call.semantics.value.semantics()?;
        let EvalAnswer::Evaluated(outcome) = semantics.evaluate(&inputs, &mut Budget::evaluation())
        else {
            return None;
        };
        let CompletionOutcome::Error { written, .. } = outcome.completion else {
            return None;
        };
        let mut failed = facts.clone();
        for store in outcome.ordered_stores.iter().take(written) {
            if let StoreOutcome::Unbind { target } = store {
                failed.unbind(texts.get(target.0.0)?, Existence::Unbound);
            }
        }
        Some(failed)
    }

    fn read_inputs(
        &mut self,
        call: &ResolvedInvocation<'_, '_>,
        args: &[WordExpr],
        base: u32,
        writes: &tcl_registry::VariableWriteProjection,
        initialises: bool,
        flow: &mut Flow,
    ) {
        let reads = self.registry.variable_read_projection(call.words);
        let reads_value = !call
            .semantics
            .traits
            .intersects(Traits::DESTROYS_VARIABLE | Traits::TOLERATES_ABSENT_VAR_READ)
            && crate::existence_query::kind_of(call.semantics.operation).is_none();
        let reads_before_write = writes
            .read_before_write_names
            .iter()
            .filter(|_| !initialises)
            .map(|name| (name.as_str(), ArgRole::VarWrite));
        let named_reads = reads
            .literal_names
            .iter()
            .filter(|_| reads_value)
            .map(|name| (name.as_str(), ArgRole::VarRead));
        self.read_named_operands(
            call,
            args,
            base,
            flow,
            named_reads.chain(reads_before_write),
        );
    }

    fn literal_output_writes(
        &self,
        call: &ResolvedInvocation<'_, '_>,
        args: &[WordExpr],
    ) -> Option<Vec<String>> {
        use tcl_registry::value_transfer::{
            Budget, EvalAnswer, LiteralInputs, OperandId, StoreOutcome,
        };

        let effective: Vec<_> = args
            .iter()
            .map(|word| {
                effective_invocation_word(
                    word,
                    &self.analyser.lexer_config(),
                    self.analyser.word_rules(),
                )
            })
            .collect();
        let texts = effective
            .iter()
            .map(|word| word.as_registry_word().literal())
            .collect::<Option<Vec<_>>>()?;
        let subcommand = call
            .subcommand
            .resolved()
            .map(|subcommand| subcommand.canonical_name);
        let mut inputs = LiteralInputs::new(
            call.canonical_command,
            subcommand,
            &texts[usize::from(subcommand.is_some())..],
            self.registry.profile(),
        );
        for (index, role) in call.arg_roles()? {
            inputs = inputs.with_role(OperandId(index), role);
        }
        let semantics = call.semantics.value.semantics()?;
        let EvalAnswer::Evaluated(outcome) = semantics.evaluate(&inputs, &mut Budget::evaluation())
        else {
            return None;
        };
        if !outcome.completion.is_normal() {
            return None;
        }
        let mut names = Vec::new();
        for store in outcome.ordered_stores {
            let name = *texts.get(store.target().0.0)?;
            match store {
                StoreOutcome::Write { .. } => names.push(name.to_owned()),
                StoreOutcome::WriteElement { key, .. } => names.push(format!("{name}({key})")),
                StoreOutcome::Preserve { .. } => {}
                _ => return None,
            }
        }
        Some(names)
    }

    fn scalar_output_conflicts(&self, facts: &Facts, name: &str) -> bool {
        if let Some((base, _)) = crate::naming::split_element_ref(name) {
            self.at(facts, base) == Existence::Bound(BindingKind::Scalar)
        } else {
            self.at(facts, name) == Existence::Bound(BindingKind::Array)
        }
    }

    /// A write of the element `name` to an array that did not exist leaves it
    /// with that element alone.
    fn starts_array(&self, facts: &mut Facts, name: &str) {
        if let Some((array, _)) = crate::naming::split_element_ref(&facts.place(name))
            && self.at(facts, array) == Existence::Unbound
        {
            let array = array.to_owned();
            facts.whole.insert(array);
        }
    }

    /// Whether the registry says that `call` writes its outputs, and leaves open
    /// what it makes of them: `vwait` returns once a script has set its variable.
    fn leaves_outputs_unstated(&self, call: &ResolvedInvocation<'_, '_>) -> bool {
        use tcl_registry::value_transfer::{
            Budget, EvalRoute, FactDomain, LiteralInputs, NoRouteReason, TransferAnswer,
        };

        let profile = self.registry.profile();
        let inputs = LiteralInputs::new(call.canonical_command, None, &[], profile);
        call.semantics.value.semantics().is_some_and(|semantics| {
            matches!(
                semantics.route(),
                EvalRoute::None {
                    reason: NoRouteReason::Declared
                }
            ) && matches!(
                semantics.transfer(FactDomain::Existence, &inputs, &mut Budget::evaluation()),
                TransferAnswer::Generic
            )
        })
    }

    fn write_outputs(
        &self,
        call: &ResolvedInvocation<'_, '_>,
        args: &[WordExpr],
        names: Vec<String>,
        must_write: bool,
        facts: &mut Facts,
    ) {
        if !must_write
            && !names.is_empty()
            && let Some(exact) = self.literal_output_writes(call, args)
        {
            use crate::naming::split_element_ref;
            let destinations: FxHashSet<&str> = exact.iter().map(String::as_str).collect();
            // The literal outcome assumes compatible destinations. A clash
            // can prevent the remaining stores and later reads from running.
            let compatible = !facts.dispatch_uncertain
                && exact.iter().all(|name| {
                    !self.scalar_output_conflicts(facts, name)
                        && split_element_ref(name)
                            .is_none_or(|(base, _)| !destinations.contains(base))
                });
            let kind = if compatible {
                BindingKind::Scalar
            } else {
                BindingKind::Either
            };
            for name in exact {
                if !self.scalar_output_conflicts(facts, &name) {
                    if compatible {
                        self.starts_array(facts, &name);
                    }
                    facts.write(&name, Existence::Bound(kind));
                }
            }
            return;
        }
        let unstated = !must_write && self.leaves_outputs_unstated(call);
        for name in names {
            let bound = Existence::Bound(BindingKind::Scalar);
            let fact = if unstated {
                Existence::Pending
            } else if must_write {
                bound
            } else {
                let prior = self.at(facts, &name);
                if prior == Existence::Pending {
                    prior
                } else {
                    prior.join(bound)
                }
            };
            self.starts_array(facts, &name);
            facts.write(&name, fact);
            if fact == Existence::MayBound {
                let place = facts.place(&name).into_owned();
                facts.offered.insert(place, false);
            }
        }
    }

    fn effects(
        &mut self,
        call: &ResolvedInvocation<'_, '_>,
        args: &[WordExpr],
        writes: tcl_registry::VariableWriteProjection,
        initialises: bool,
        command: Span,
        flow: &mut Flow,
    ) {
        let traits = call.semantics.traits;
        if self.unbind_evidence == UnbindEvidence::ExactCompletion
            && traits.contains(Traits::DESTROYS_VARIABLE)
            && let Some(failed) = self.unbind_error(call, flow)
        {
            flow.normal = None;
            self.join_completion(flow, Some(Code::Error), Some(failed));
            return;
        }
        let Some(facts) = flow.normal.as_mut() else {
            return;
        };
        let assigned = if call.semantics.value.writes_value_word() && args.len() == 2 {
            self.word_value(call, args, command.start(), facts)
        } else {
            self.stored_value(call, &writes, facts)
        };
        let dispatch_uncertain = facts.dispatch_uncertain;
        let transitions = call.state_transitions();
        self.note_definitions(call, &transitions, command);
        let establishes_trace = transitions.facts().iter().any(|fact| {
            crate::command_binding::may_establish_alias_trace(&fact.transition, traits)
        });
        self.may_have_trace |= establishes_trace;
        self.traced |= establishes_trace;
        if establishes_trace {
            self.unbind_evidence = UnbindEvidence::TracePossible;
        } else if self.unbind_evidence == UnbindEvidence::ExactCompletion
            && transitions.variable_aliases().next().is_some()
        {
            self.unbind_evidence = UnbindEvidence::TraceFree;
        }
        facts.dispatch_uncertain |=
            transitions.command_resolution_impact() != tcl_registry::CommandResolutionImpact::None;
        if traits.contains(Traits::SOURCES_FILE) {
            facts.widen_places();
        } else if writes.opaque_variable_frame {
            match computed_element_arrays(call, args) {
                Some(arrays) => {
                    for array in arrays {
                        facts.write(array, Existence::Pending);
                    }
                }
                None => facts.widen_places(),
            }
        }
        for alias in transitions.variable_aliases() {
            facts.link(alias, self.registry);
            // `variable x 1` also gives the variable it links a value.
            if alias.writes_value
                && let Some(local) = alias.local.literal()
            {
                facts.write(local, Existence::Bound(BindingKind::Scalar));
            }
        }
        let assigned = assigned.and_then(|value| {
            let [name] = writes.literal_names.as_slice() else {
                return None;
            };
            Some((facts.place(name).into_owned(), value))
        });
        let must_write = call.semantics.value.writes_value_word()
            || traits.contains(Traits::UNCONDITIONAL_VARIABLE_WRITE)
            || initialises;
        // `array unset` says only which array it may take elements from.
        let reduced = traits
            .contains(ARRAY_REDUCTION)
            .then(|| writes.literal_names.clone());
        self.write_outputs(call, args, writes.literal_names, must_write, facts);
        facts.values.extend(assigned);
        for name in reduced.into_iter().flatten() {
            let place = facts.place(&name);
            facts.unbound.insert(globalless(&place).to_owned());
        }
        if traits.contains(Traits::DESTROYS_VARIABLE) {
            let removed = self.removed();
            for name in self
                .registry
                .variable_read_projection(call.words)
                .literal_names
            {
                facts.unbind(&name, removed);
            }
        }
        self.finish_invocation(call, args, flow, dispatch_uncertain);
    }

    /// Record the commands that a script of another frame, `text`, defines.
    fn note_definitions_in(&mut self, text: &str, start: u32, depth: u32) {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            return;
        }
        let config = self.analyser.lexer_config();
        let map = map_of(self.map, text, start);
        for segment in segment_commands_with_offset_and_config(text, start, config) {
            let tokens = CommandTokens::from_segmented(&map, config, &segment);
            let Some((head, args)) = tokens.word_exprs.split_first() else {
                continue;
            };
            let Some(lookup) = resolved_head(self.analyser, head, 0) else {
                continue;
            };
            let values = arguments(args);
            let words = InvocationWords::structured(InvocationWord::Literal(&lookup), &values);
            let resolution = (self.registry)
                .resolve_structured_invocation(words, self.registry.own_surface_query());
            if let Some(call) = resolution.resolved() {
                let command = whole_span(&self.analyser.source, (head, args), 0);
                self.note_definitions(&call, &call.state_transitions(), command);
                if !(call.semantics.traits)
                    .intersects(Traits::DEFINES_PROCEDURE | Traits::DEFERS_BODY)
                {
                    for (index, role) in call.arg_roles().unwrap_or_default() {
                        if role == ArgRole::Body
                            && let Some(word) = args.get(index)
                            && let Some((text, start)) = source_literal_word(word, 0)
                        {
                            self.note_definitions_in(text, start, depth + 1);
                        }
                    }
                }
            }
        }
    }

    /// Record the commands that `call`, at `command`, defines.
    fn note_definitions(
        &mut self,
        call: &ResolvedInvocation<'_, '_>,
        transitions: &StateTransitions,
        command: Span,
    ) {
        for fact in transitions.facts() {
            let StateTransition::CommandBinding(binding) = &fact.transition else {
                continue;
            };
            match binding {
                // The index has those outside the scripts of tests.
                CommandBindingTransition::Define { name, .. } => {
                    let name = name.literal().unwrap_or_default();
                    if !self.guards.defines(name, command.start()) {
                        let again = self.defined.defines_again(name);
                        let written = self.guards.define_in_script((name, again), command);
                        self.defined.writes.add(&written);
                    }
                }
                CommandBindingTransition::Alias { alias, .. } => {
                    let name = alias.literal().unwrap_or_default();
                    let words = call.words.arguments();
                    let again = self.defined.defines_again(name);
                    let written = self.guards.alias_in_script((name, again), words);
                    self.defined.writes.add(&written);
                }
                _ => {}
            }
        }
    }

    /// The second argument of `call`: a literal, or `[dict create k 1]`.
    fn word_value(
        &self,
        call: &ResolvedInvocation<'_, '_>,
        args: &[WordExpr],
        at: u32,
        facts: &Facts,
    ) -> Option<String> {
        if let Some(value) = call.words.arguments().literal_at(1) {
            return Some(value.to_owned());
        }
        let WordExpr::CommandSubstitution { spelling, .. } = &args[1] else {
            return None;
        };
        let trusted = |head: &str| {
            let verdict = self.analyser.head_identities.verdict_at(head, at);
            matches!(verdict, HeadVerdict::Builtin(target)
                if target.trim_start_matches("::") == head.trim_start_matches("::"))
        };
        (!facts.opaque && !facts.dispatch_uncertain)
            .then(|| self.fold_bracket(spelling, &trusted, facts))
            .flatten()
    }

    /// What `call` makes of the known value of the one variable it writes, as
    /// `dict unset d k` does.
    fn stored_value(
        &self,
        call: &ResolvedInvocation<'_, '_>,
        writes: &tcl_registry::VariableWriteProjection,
        facts: &Facts,
    ) -> Option<String> {
        use tcl_registry::value_transfer::{
            Budget, CompletionOutcome, EvalAnswer, ExactValue, LiteralInputs, OperandId,
            StoreOutcome,
        };

        let [name] = writes.literal_names.as_slice() else {
            return None;
        };
        let value = facts.values.get(&*facts.place(name))?;
        // A loop may come here again with another value.
        if self.around.repeats || facts.opaque || facts.dispatch_uncertain || !self.knows_values() {
            return None;
        }
        let words = call.words.arguments();
        let texts: Vec<_> = (0..words.exact_argv_len()?)
            .map(|index| words.literal_at(index))
            .collect::<Option<_>>()?;
        let profile = self.registry.profile();
        let mut inputs = LiteralInputs::new(call.canonical_command, None, &texts, profile)
            .with_prior(name, ExactValue::from_literal(value))
            .with_existence(name, self.at(facts, name));
        for (index, role) in call.arg_roles()? {
            inputs = inputs.with_role(OperandId(index), role);
        }
        let semantics = call.semantics.value.semantics()?;
        let EvalAnswer::Evaluated(outcome) = semantics.evaluate(&inputs, &mut Budget::evaluation())
        else {
            return None;
        };
        let [StoreOutcome::Write { value, .. }] = outcome.ordered_stores.as_slice() else {
            return None;
        };
        let completes = matches!(outcome.completion, CompletionOutcome::Normal);
        let value = value.as_str().ok().filter(|_| completes);
        value.map(ToString::to_string)
    }

    /// What an `unset` leaves of a variable, which a trace may set again.
    fn removed(&self) -> Existence {
        if self.unbind_evidence == UnbindEvidence::TracePossible {
            Existence::Pending
        } else {
            Existence::Unbound
        }
    }

    fn finish_invocation(
        &self,
        call: &ResolvedInvocation<'_, '_>,
        args: &[WordExpr],
        flow: &mut Flow,
        dispatch_uncertain: bool,
    ) {
        let terminal = match self.registry.invocation_completion_knowledge(
            call.canonical_command,
            call.words.arguments(),
            self.registry.own_surface_query(),
        ) {
            Some(InvocationCompletionKnowledge::Exact(ExactInvocationCompletion::Tcl(code))) => {
                (code != Code::Ok).then_some(Some(code))
            }
            Some(InvocationCompletionKnowledge::Exact(ExactInvocationCompletion::ProcessExit))
                if !dispatch_uncertain =>
            {
                flow.normal = None;
                return;
            }
            Some(InvocationCompletionKnowledge::Dynamic) => None,
            Some(_) => Some(None),
            None => call
                .semantics
                .traits
                .contains(Traits::TERMINATES_BLOCK)
                .then_some(None),
        };
        // `throw` leaves by an error with the code it is given.
        let raised = (terminal == Some(None))
            .then(|| self.raised_error_code(call, args))
            .flatten();
        let terminal = terminal.map(|code| code.or(raised.as_ref().map(|_| Code::Error)));
        if let Some(code) = terminal {
            if dispatch_uncertain {
                let stopped = flow.normal.clone();
                self.join_completion(flow, None, stopped);
            } else if code == Some(Code::Error) {
                self.fail(flow, raised.or_else(|| self.raised_error_code(call, args)));
            } else {
                let stopped = flow.normal.take();
                self.join_completion(flow, code, stopped);
            }
        }
    }

    /// The `-errorcode` of the error that `call` raises, where its words say.
    fn raised_error_code(
        &self,
        call: &ResolvedInvocation<'_, '_>,
        args: &[WordExpr],
    ) -> Option<String> {
        use tcl_registry::value_transfer::{
            Budget, CompletionOutcome, EvalAnswer, ExactValueOrUnavailable, LiteralInputs,
            OperandId,
        };

        call.words.arguments().exact_argv_len()?;
        let config = self.analyser.lexer_config();
        let rules = self.analyser.word_rules();
        let values: Vec<_> = args
            .iter()
            .map(|word| effective_invocation_word(word, &config, rules))
            .collect();
        let words: Vec<_> = values
            .iter()
            .map(|word| word.as_registry_word().literal())
            .collect();
        let texts: Vec<_> = words.iter().map(|word| word.unwrap_or_default()).collect();
        let profile = self.registry.profile();
        let mut inputs = LiteralInputs::new(call.canonical_command, None, &texts, profile);
        for (index, _) in words.iter().enumerate().filter(|(_, word)| word.is_none()) {
            inputs = inputs.with_unproven(OperandId(index));
        }
        let semantics = call.semantics.value.semantics()?;
        let EvalAnswer::Evaluated(outcome) = semantics.evaluate(&inputs, &mut Budget::evaluation())
        else {
            return None;
        };
        match outcome.completion {
            CompletionOutcome::Error {
                error_code: ExactValueOrUnavailable::Exact(code),
                ..
            } => String::from_utf8(code.bytes).ok(),
            _ => None,
        }
    }

    fn phases(
        &mut self,
        args: &[WordExpr],
        base: u32,
        phases: OrderedCallerScripts,
        flow: &mut Flow,
        depth: u32,
    ) {
        self.guard = phases
            .guard
            .and_then(|index| Some(absolute_span(args.get(index)?.source().span, base)));
        let mut scripts = Flow {
            normal: flow.normal.take(),
            ..Flow::default()
        };
        for index in [phases.setup, phases.body].into_iter().flatten() {
            self.phase_script(&args[index], base, &mut scripts, depth);
        }
        // A command that is not known is taken to succeed.
        let normal = scripts.normal.clone();
        for (_, failed) in scripts
            .stopped
            .iter_mut()
            .filter(|(code, _)| code.is_none())
        {
            let mut path = Some(std::mem::take(failed));
            self.assume_a_pass_ran(&mut path, normal.as_ref());
            *failed = path.unwrap_or_default();
        }
        self.observe_completion(&mut scripts);
        scripts.set_conditional(false);
        if let Some(index) = phases.cleanup {
            self.phase_script(&args[index], base, &mut scripts, depth);
        }
        self.observe_completion(&mut scripts);
        self.guard = None;
        flow.normal = scripts.normal;
    }
}

fn case_word_form(word: &WordExpr) -> crate::value_transfer::WordForm {
    use crate::ir::Provenance;
    use crate::value_transfer::WordForm;

    match word {
        WordExpr::Literal { source, .. } if source.provenance == Provenance::Source => {
            WordForm::Bare
        }
        WordExpr::BracedLiteral { source, .. } if source.provenance == Provenance::Source => {
            WordForm::Braced
        }
        _ => WordForm::Unproven,
    }
}

fn selected_case_body(
    selection: &crate::value_transfer::LiteralSelection,
    clauses: usize,
) -> Option<CaseSelection> {
    let [body] = selection.fact.bodies.as_slice() else {
        return None;
    };
    (selection.clauses == clauses && selection.fact.writes.iter().all(Vec::is_empty))
        .then(|| body.map_or(CaseSelection::NoBody, CaseSelection::Body))
}

fn completion_paths(flow: Flow) -> impl Iterator<Item = (Option<Code>, Facts)> {
    flow.normal
        .map(|normal| (Some(Code::Ok), normal))
        .into_iter()
        .chain(flow.stopped)
}

/// Whether `trap pattern` takes the error that stopped the path `facts`.
fn traps_code(facts: &Facts, pattern: &str, escapes: EscapeSyntax) -> Option<bool> {
    error_code_starts_with(facts.error_code.as_deref()?, pattern, escapes)
}

/// Whether the elements of `pattern` begin the error code `code`.
fn error_code_starts_with(code: &str, pattern: &str, escapes: EscapeSyntax) -> Option<bool> {
    let code = tcl_syntax::list::split_list_in(code, escapes).ok()?;
    let pattern = tcl_syntax::list::split_list_in(pattern, escapes).ok()?;
    Some(code.starts_with(&pattern))
}

/// The existence facts `expr` proves of the frame's own variables.
fn local_predicate_edges(
    expr: &ExprNode,
    reading: ConditionReading<'_>,
    facts: Option<&Facts>,
) -> EdgeFacts {
    let Some(facts) = facts.filter(|facts| !facts.opaque && !facts.dispatch_uncertain) else {
        return EdgeFacts::default();
    };
    let own = |fact: &PlaceFact| {
        let place = &*facts.place(&fact.place);
        let base = crate::naming::split_element_ref(place).map_or(place, |(array, _)| array);
        matches!(fact.fact, FactView::Domain(DomainFact::Existence(_)))
            && tcl_syntax::naming::is_bare_var_name(base)
            && !tcl_syntax::naming::is_qualified(base.as_bytes())
    };
    let mut edges = condition_edge_facts(expr, reading);
    edges.on_true.retain(own);
    edges.on_false.retain(own);
    edges
}

/// The command whose result is true wherever `expr` is `truth`, with the count
/// it is at least where `expr` compares it with one.
fn truthy_command(expr: &ExprNode, truth: bool) -> Option<(&ExprNode, usize)> {
    use crate::expr_ast::BinOp;
    let (op, left, right) = match expr {
        ExprNode::Command { .. } => return truth.then_some((expr, 1)),
        ExprNode::Binary { op, left, right } => (op, left, right),
        _ => return None,
    };
    let (ExprNode::Command { .. }, ExprNode::Literal { text, .. }) = (&**left, &**right) else {
        return None;
    };
    let value: i64 = text.trim().parse().ok()?;
    let least = match (op, truth) {
        (BinOp::Eq | BinOp::Ge, true) | (BinOp::Ne | BinOp::Lt, false) => value,
        (BinOp::Gt, true) | (BinOp::Le, false) => value.checked_add(1)?,
        (BinOp::Ne, true) | (BinOp::Eq, false) if value == 0 => 1,
        _ => return None,
    };
    let count = usize::try_from(least).ok().filter(|&count| count > 0)?;
    Some((left, count))
}

/// Which half of `expr` ([`Condition::split`]) a command it tests returns 0 in.
fn zero_half(expr: &ExprNode) -> Option<usize> {
    use crate::expr_ast::BinOp;
    match expr {
        ExprNode::Command { .. } => Some(1),
        ExprNode::Binary { op, left, right } => match (op, &**left, &**right) {
            (op, ExprNode::Command { .. }, ExprNode::Literal { text, .. })
                if text.trim() == "0" =>
            {
                match op {
                    BinOp::Eq => Some(0),
                    BinOp::Ne => Some(1),
                    _ => None,
                }
            }
            _ => None,
        },
        _ => None,
    }
}

/// Where each command substitution of `expr` starts.
fn bracket_offsets(expr: &ExprNode) -> Vec<u32> {
    let brackets = brackets(expr).into_iter();
    brackets.map(|(start, _)| start).collect()
}

/// The length of the texts [`Reads::expression_tree`] may run in `expr`.
fn bracket_lengths(expr: &ExprNode) -> usize {
    let brackets = brackets(expr).into_iter();
    brackets.map(|(_, text)| text.len()).sum()
}

/// The command substitutions of `expr`, each with where it starts.
fn brackets(expr: &ExprNode) -> Vec<(u32, &str)> {
    let mut found = Vec::new();
    visit_operands(expr, &mut |node| {
        if let ExprNode::Command { start, text, .. } = node {
            found.push((*start, text.as_str()));
        }
    });
    found
}

/// Calls `visit` on each operand of `expr` that is not an operation.
fn visit_operands<'e>(expr: &'e ExprNode, visit: &mut impl FnMut(&'e ExprNode)) {
    let mut pending = vec![expr];
    while let Some(node) = pending.pop() {
        match node {
            ExprNode::Unary { operand, .. } => pending.push(operand),
            ExprNode::Binary { left, right, .. } => pending.extend([&**left, &**right]),
            ExprNode::Ternary {
                condition,
                true_branch,
                false_branch,
            } => pending.extend([&**condition, &**true_branch, &**false_branch]),
            ExprNode::Call { args, .. } => pending.extend(args),
            _ => visit(node),
        }
    }
}

/// The arrays whose elements `call` writes, where every name it writes and
/// does not spell out is an element of a named one (`a($k)`).
fn computed_element_arrays<'w>(
    call: &ResolvedInvocation<'_, '_>,
    args: &'w [WordExpr],
) -> Option<Vec<&'w str>> {
    let words = call.words.arguments();
    call.arg_roles()?
        .into_iter()
        .filter(|&(index, role)| role == ArgRole::VarWrite && words.literal_at(index).is_none())
        .map(|(index, _)| {
            let WordExpr::Template {
                parts,
                rejected: None,
                ..
            } = args.get(index)?
            else {
                return None;
            };
            let (WordPart::Text { text: head, .. }, WordPart::Text { text: tail, .. }) =
                (parts.first()?, parts.last()?)
            else {
                return None;
            };
            let (array, _) = head.split_once('(')?;
            (tcl_syntax::naming::is_bare_var_name(array) && tail.ends_with(')')).then_some(array)
        })
        .collect()
}

/// Where the command of these words stands in `source`.
fn whole_span(source: &str, (head, args): (&WordExpr, &[WordExpr]), base: u32) -> Span {
    let last = args.last().unwrap_or(head).source().span;
    let (start, mut end) = (last.start() + base, last.end() + base);
    // A word's span leaves out what closes it.
    let closer = match source.as_bytes().get(start as usize) {
        Some(b'{') => Some(&b'}'),
        Some(b'[') => Some(&b']'),
        Some(b'"') => Some(&b'"'),
        _ => None,
    };
    if closer.is_some() && source.as_bytes().get(end as usize) == closer {
        end += 1;
    }
    Span::new(head.source().span.start() + base, end)
}

fn absolute_span(span: Span, base: u32) -> Span {
    Span::new(base + span.start(), base + span.end())
}

fn resolved_head(analyser: &Analyser, word: &WordExpr, base: u32) -> Option<String> {
    let value = effective_invocation_word(word, &analyser.lexer_config(), analyser.word_rules());
    let head = value.as_registry_word().literal()?;
    called_command(analyser, head, base + word.source().span.start())
}

/// The registry command a call of `head` at `at` runs, if it runs one.
pub(super) fn called_command(analyser: &Analyser, head: &str, at: u32) -> Option<String> {
    let identities = &analyser.head_identities;
    if let HeadVerdict::Builtin(target) = identities.verdict_at(head, at)
        && target != head
    {
        return Some(target);
    }
    let target = identities.called_command_at(analyser.registry.as_deref()?, head, at)?;
    // The realm has no fact for a procedure whose name was free.
    let own = target != head
        && analyser
            .result
            .all_procs
            .keys()
            .any(|name| tcl_syntax::naming::key_holder_and_tail(name).1 == head);
    (!own).then(|| target.to_owned())
}

fn is_declared_head(declared: &FxHashSet<String>, namespace: &str, name: &str) -> bool {
    !declared.is_empty()
        && bareword_resolution_candidates(namespace, name)
            .iter()
            .any(|candidate| declared.contains(candidate))
}

fn arguments(words: &[WordExpr]) -> Vec<InvocationWord<'_>> {
    words
        .iter()
        .map(crate::registry_invocation::invocation_word)
        .collect()
}

/// The buffer the positions in `text`, a script that starts at `base`, are read
/// from: the document, or `text` itself where the script is carried and no
/// document holds it ([`crate::carried`]).
fn map_of<'t>(document: &'t SourceMap<'t>, text: &'t str, base: u32) -> Cow<'t, SourceMap<'t>> {
    if crate::carried::is_carried_position(base) {
        Cow::Owned(SourceMap::new(text).with_base(base, 0, 0))
    } else {
        Cow::Borrowed(document)
    }
}

/// The command that `{*}{set b 1}` runs, and where it starts: a list whose text
/// is the command's own.
fn expanded_command(word: &WordExpr, origin: u32) -> Option<(&str, u32)> {
    let WordExpr::Expand { word, .. } = word else {
        return None;
    };
    source_literal_word(word, origin)
        .filter(|(text, _)| !text.contains(['$', '[', '\\', ';', '"', '#', '\n']))
}

fn source_literal_word(word: &WordExpr, origin: u32) -> Option<(&str, u32)> {
    use crate::ir::Provenance;
    match word {
        WordExpr::BracedLiteral { text, source } if source.provenance == Provenance::Source => {
            Some((text.as_str(), origin + source.span.start() + 1))
        }
        WordExpr::Literal { text, source } if source.provenance == Provenance::Source => {
            Some((text.as_str(), origin + source.span.start()))
        }
        WordExpr::Template {
            parts,
            rejected: None,
            ..
        } => match parts.as_slice() {
            [WordPart::Text { text, source }]
                if source.provenance == Provenance::Source && !text.contains('\\') =>
            {
                Some((text.as_str(), origin + source.span.start()))
            }
            _ => None,
        },
        _ => None,
    }
}

#[derive(Clone, Copy)]
enum Projection<'a> {
    Phases(OrderedCallerScripts),
    Invocation,
    /// The command at a span, which the CFG keeps without its words.
    Source(Span),
    /// The words at a span of a control command, before it dispatches.
    Words(Span),
    /// A condition and where its text starts.
    Condition(&'a ExprNode, u32),
    /// Only the bodies in its words need an order. The CFG verdict stays; the
    /// replay adds the reads those bodies' own writes hide from it.
    BodyWrites,
}

fn projection(
    analyser: &Analyser,
    registry: &CommandRegistry,
    (declared_heads, execution_namespace): (&FxHashSet<String>, &str),
    statement: &Statement,
    (head, args): (&WordExpr, &[WordExpr]),
    base: u32,
    host_count: &mut usize,
) -> Option<Projection<'static>> {
    let lookup = resolved_head(analyser, head, base)?;
    if is_declared_head(declared_heads, execution_namespace, &lookup) {
        return None;
    }
    let spec = registry.get(&lookup)?;
    let eager_scripts = args.iter().any(WordExpr::may_substitute_command);
    if let Some(test) = spec.test_call {
        // A selected host may install a trace even when we decline to replay it.
        *host_count += 1;
        let values = arguments(args);
        return test
            .scripts(InvocationArguments::structured(&values))
            .map(Projection::Phases);
    }
    if matches!(statement, Statement::Barrier { .. })
        && spec.lowering_hook == Some(LoweringHookId::While)
    {
        return Some(Projection::Invocation);
    }
    if !matches!(statement, Statement::Call { .. }) {
        return None;
    }
    if runs_ordered_scripts(analyser, registry, &lookup, args, base, 0) {
        *host_count += 1;
        return Some(Projection::Invocation);
    }
    if !eager_scripts {
        return None;
    }
    let embedded = crate::ir_helpers::evaluated_command_substitutions(statement, registry);
    if embedded.opaque {
        return None;
    }
    let (mut needs_ordered_reads, mut writes_in_body) = (false, false);
    for (position, words) in embedded.all_commands().enumerate() {
        if embedded.is_in_body(position) {
            writes_in_body |= !written_by(words, registry).is_empty();
            continue;
        }
        let (head, args) = words.split_first()?;
        let head = head.literal()?;
        let lookup = analyser
            .head_identities
            .resolve(head, statement.span().start() + base);
        if is_declared_head(declared_heads, execution_namespace, lookup.spec_name()) {
            return None;
        }
        let values: Vec<_> = args
            .iter()
            .map(crate::ir_helpers::CommandWord::invocation_word)
            .collect();
        let words =
            InvocationWords::structured(InvocationWord::Literal(lookup.spec_name()), &values);
        let call = registry
            .resolve_structured_invocation(words, registry.own_surface_query())
            .resolved()?;
        let frame_script = registry
            .frame_effect(call.canonical_command)
            .and_then(|effect| {
                let args: Vec<_> = values
                    .iter()
                    .map(|word| word.literal().unwrap_or_default())
                    .collect();
                effect.current_frame_script_start(&args, registry)
            });
        if frame_script.is_some_and(|start| values.len() != start + 1) {
            // The frames owner interprets concatenated script fragments. The
            // single-source-word projection cannot map those fragments.
            return None;
        }
        let writes_frame = frame_script.is_some();
        needs_ordered_reads |= writes_frame
            || call.semantics.value.writes_value_word()
            || call.semantics.traits.contains(Traits::READS_BEFORE_WRITE)
            || !registry
                .variable_write_projection(words)
                .literal_names
                .is_empty()
            || crate::existence_query::kind_of(call.semantics.operation).is_some();
    }
    if needs_ordered_reads {
        Some(Projection::Invocation)
    } else {
        writes_in_body.then_some(Projection::BodyWrites)
    }
}

/// Whether a body that `head` runs in this frame (`catch {test …}`) calls a
/// command with ordered scripts, whose reads only a replay sees.
fn runs_ordered_scripts(
    analyser: &Analyser,
    registry: &CommandRegistry,
    head: &str,
    args: &[WordExpr],
    base: u32,
    depth: u32,
) -> bool {
    if MAX_BRACKET_TEXT_DEPTH.exceeded(depth)
        || (registry.get(head)).is_none_or(|spec| spec.body_kind != BodyKind::Plain)
    {
        return false;
    }
    let values = arguments(args);
    let texts: Vec<_> = (values.iter())
        .map(|value| value.literal().unwrap_or_default())
        .collect();
    let bodies = registry.arg_indices_for_role(head, &texts, ArgRole::Body);
    let (config, document) = (analyser.lexer_config(), analyser.cached_source_map());
    bodies.into_iter().any(|index| {
        let body = args
            .get(index)
            .and_then(|word| source_literal_word(word, base));
        body.is_some_and(|(text, start)| {
            let map = map_of(&document, text, start);
            segment_commands_with_offset_and_config(text, start, config)
                .iter()
                .any(|segment| {
                    let tokens = CommandTokens::from_segmented(&map, config, segment);
                    let Some((head, args)) = tokens.word_exprs.split_first() else {
                        return false;
                    };
                    resolved_head(analyser, head, 0).is_some_and(|head| {
                        (registry.get(&head)).is_some_and(|spec| spec.test_call.is_some())
                            || runs_ordered_scripts(analyser, registry, &head, args, 0, depth + 1)
                    })
                })
        })
    })
}

/// The names one command in a body writes.
fn written_by(
    words: &Vec<crate::ir_helpers::CommandWord>,
    registry: &CommandRegistry,
) -> Vec<String> {
    crate::ir_helpers::variable_write_effects_from_commands([words], registry).names
}

/// Whether statement `at` of `block` may run scripts a replay would cover.
fn hosts_scripts(
    analyser: &Analyser,
    registry: &CommandRegistry,
    fu: &FunctionUnit,
    block: BlockId,
    at: usize,
) -> bool {
    let statement = &fu.ssa.blocks[&block].statements[at].statement;
    let (Statement::Call { tokens, .. } | Statement::Barrier { tokens, .. }) = statement else {
        return false;
    };
    let head = tokens.as_ref().and_then(|tokens| tokens.words().first());
    let Ok(base) = u32::try_from(fu.base_offset) else {
        return true;
    };
    head.and_then(|head| resolved_head(analyser, head, base))
        .and_then(|name| registry.get(&name))
        .is_none_or(|spec| spec.test_call.is_some())
}

fn eager_entry_index(
    fu: &FunctionUnit,
    registry: &CommandRegistry,
    config: tcl_lexer::LexerConfig,
    block: BlockId,
    name: &str,
    index: i32,
    prelude: &std::ops::Range<usize>,
) -> i32 {
    // The existence rung is sparse at statements that do not use the name.
    // Rewind when the synthetic prelude can change this particular place.
    let affected = !prelude.is_empty()
        && fu.ssa.var_symbol(name).is_some_and(|symbol| {
            fu.ssa.blocks[&block].statements[prelude.clone()]
                .iter()
                .any(|statement| {
                    statement.defs.contains_key(&symbol)
                        || crate::sccp::may_clobber_existence(
                            &statement.statement,
                            (&fu.ssa, &fu.cfg),
                            registry,
                            config,
                            (name, Existence::Bound(BindingKind::Either)),
                        )
                })
        });
    if affected {
        i32::try_from(prelude.start).expect("the prelude precedes the host")
    } else {
        index
    }
}

struct ProjectionCall<'a> {
    block: BlockId,
    /// The statement, or -1 for the block's terminator.
    index: i32,
    /// `None` where the projection holds the source itself.
    tokens: Option<&'a CommandTokens>,
    args: Cow<'a, [WordExpr]>,
    projection: Projection<'a>,
    prelude: std::ops::Range<usize>,
}

impl ProjectionCall<'_> {
    /// Where the host starts: before the effects lowering gives its words.
    fn start(&self) -> (BlockId, i32) {
        let start = i32::try_from(self.prelude.start).expect("projection index");
        (self.block, start)
    }

    /// The word that states what may skip the scripts.
    fn guard(&self, base: u32) -> Option<Span> {
        let Projection::Phases(phases) = self.projection else {
            return None;
        };
        let word = self.args.get(phases.guard?)?;
        Some(absolute_span(word.source().span, base))
    }

    fn entry_existence(
        &self,
        analyser: &Analyser,
        fu: &FunctionUnit,
        frame: &ReadFrame<'_>,
        registry: &CommandRegistry,
        name: &str,
        replayed: &Replayed,
    ) -> Existence {
        let point = eager_entry_index(
            fu,
            registry,
            analyser.lexer_config(),
            self.block,
            name,
            self.index,
            &self.prelude,
        );
        let entry = if matches!(self.projection, Projection::Phases(_)) {
            OrderedEntry::SelectedScript
        } else if point != self.index || matches!(self.projection, Projection::Words(_)) {
            // The point of a header states only what its brackets read.
            OrderedEntry::BeforePrelude
        } else {
            OrderedEntry::Invocation
        };
        let earlier = |at: usize, name: &str| {
            replayed.0.get(&(self.block, at)).map_or_else(
                || {
                    if hosts_scripts(analyser, registry, fu, self.block, at) {
                        EarlierScript::Unknown
                    } else {
                        EarlierScript::NoScript
                    }
                },
                |(facts, guarded)| facts.leave(name, *guarded),
            )
        };
        analyser.ordered_entry_existence(fu, frame, self.block, point, name, (entry, &earlier))
    }

    fn trace_evidence(
        &self,
        trace_possible: bool,
        frame_trace: TraceEvidence,
        host_count: usize,
    ) -> (bool, UnbindEvidence) {
        let may_have_trace = match self.projection {
            Projection::Phases(phases) => trace_possible || phases.cleanup.is_some(),
            _ => true,
        };
        let selected = matches!(self.projection, Projection::Phases(_));
        let unbind = if frame_trace == TraceEvidence::Possible || host_count > usize::from(selected)
        {
            UnbindEvidence::TracePossible
        } else if selected {
            UnbindEvidence::TraceFree
        } else {
            UnbindEvidence::ExactCompletion
        };
        (may_have_trace, unbind)
    }

    /// The work this replay may do. Every traversal of a source script is
    /// charged, including replays of a finally clause reached by multiple
    /// completion paths.
    fn work(&self) -> usize {
        let source = match self.projection {
            Projection::Source(span) | Projection::Words(span) => span.as_range().len(),
            Projection::Condition(expr, _) => bracket_lengths(expr),
            Projection::Phases(_) | Projection::Invocation | Projection::BodyWrites => self
                .args
                .iter()
                .map(|word| word.source().span.as_range().len())
                .sum(),
        };
        source.saturating_mul(MAX_BRACKET_TEXT_DEPTH.0 as usize)
    }

    fn replay(
        &self,
        reads: &mut Reads<'_>,
        (links, values): (Links, FxHashMap<String, String>),
        base: u32,
    ) -> Option<Flow> {
        let mut flow = Flow::continuing(Facts {
            values,
            links,
            ..Facts::default()
        });
        match self.projection {
            Projection::Phases(phases) => {
                reads.words(&self.args, base, &mut flow, 0);
                reads.phases(&self.args, base, phases, &mut flow, 0);
            }
            Projection::Invocation | Projection::BodyWrites => {
                let tokens = self.tokens?;
                reads.command(
                    &tokens.word_exprs,
                    InvocationTokens::Cfg(tokens, base),
                    &mut flow,
                    0,
                );
            }
            Projection::Source(span) => {
                let text = reads.analyser.source.get(span.as_range())?;
                reads.script(text, span.start(), &mut flow, 0);
            }
            Projection::Words(span) => {
                let text = reads.analyser.source.get(span.as_range())?;
                reads.header(text, span.start(), &mut flow)?;
            }
            Projection::Condition(expr, start) => {
                reads.expression_tree(expr, start, &mut flow, 0);
            }
        }
        // Unmapped scripts and resolution changes leave the CFG verdict in use.
        (reads.complete
            && (matches!(self.projection, Projection::Phases(_)) || flow.dispatch_is_certain()))
        .then_some(flow)
    }
}

/// The arguments of a test-definition command whose options are written in one
/// word, with each option as a word. The statement keeps the one word, because
/// the bytecode does.
fn unpacked_arguments(
    analyser: &Analyser,
    registry: &CommandRegistry,
    span: Span,
    (head, args): (&WordExpr, &[WordExpr]),
    base: u32,
) -> Option<Vec<WordExpr>> {
    let packed = |name: &str| {
        let spec = registry.get(name)?;
        spec.test_call?.packed_at(args.len()).map(|_| spec)
    };
    let spec = packed(&resolved_head(analyser, head, base)?)?;
    let config = analyser.lexer_config();
    // Positions stay relative to `base`, as those of the statement are.
    let source = analyser.source.get(base as usize..)?;
    let text = source.get(span.as_range())?;
    let command = segment_commands_with_offset_and_config(text, span.start(), config)
        .into_iter()
        .next()?;
    let whole = unpacked(source, spec, &command, config)?;
    let map = SourceMap::new(text).with_base(span.start(), 0, 0);
    let mut words = CommandTokens::from_segmented(&map, config, &whole).word_exprs;
    words.remove(0);
    Some(words)
}

fn projection_calls<'a>(
    analyser: &Analyser,
    registry: &CommandRegistry,
    declared_heads: &FxHashSet<String>,
    fu: &'a FunctionUnit,
    frame: &ReadFrame<'_>,
    base: u32,
    made: &[((BlockId, i32), Links)],
) -> (Vec<ProjectionCall<'a>>, usize) {
    let mut calls = Vec::new();
    let mut host_count = 0;
    // A spelling may refer to another cell. Unless each link is one to a place
    // in this frame, and no trace may undo a write through it, the verdict on
    // the statement has more evidence.
    let knows_cells = frame.scope_aliases.iter().all(|alias| {
        frame.trace_evidence != TraceEvidence::Possible
            && (made.iter()).any(|(_, links)| links.within_frame().contains(alias))
    });
    for &block in frame.considered {
        let Some(cfg_block) = fu.cfg.blocks.get(&block) else {
            continue;
        };
        for (entry_index, statement) in cfg_block.statements.iter().enumerate() {
            if let Some(call) = effects_call(fu, block, entry_index, base)
                && knows_cells
            {
                calls.push(call);
                continue;
            }
            let (Statement::Call {
                tokens: Some(tokens),
                ..
            }
            | Statement::Barrier {
                tokens: Some(tokens),
                ..
            }) = statement
            else {
                continue;
            };
            let Some((head, args)) = tokens.word_exprs.split_first() else {
                continue;
            };
            let args = unpacked_arguments(analyser, registry, statement.span(), (head, args), base)
                .map_or(Cow::Borrowed(args), Cow::Owned);
            let Some(projection) = projection(
                analyser,
                registry,
                (declared_heads, frame.execution_namespace),
                statement,
                (head, &args),
                base,
                &mut host_count,
            ) else {
                continue;
            };
            if !matches!(projection, Projection::Phases(_)) && !knows_cells {
                continue;
            }
            let Ok(index) = i32::try_from(entry_index) else {
                continue;
            };
            // Synthetic word effects describe what the whole host may do.
            // Its first argument still sees the state from before those effects.
            let prelude = cfg_block.statements[..entry_index]
                .iter()
                .rev()
                .take_while(|stmt| {
                    stmt.synthetic_marker().is_some() && stmt.span() == statement.span()
                })
                .count();
            calls.push(ProjectionCall {
                block,
                index,
                tokens: Some(tokens),
                args,
                projection,
                prelude: entry_index - prelude..entry_index,
            });
        }
    }
    calls.retain(|call| {
        !frame
            .unseen
            .may_write_an_unplaced_name_before(call.block, call.index)
    });
    sort_in_execution_order(fu, &mut calls);
    (calls, host_count)
}

/// The replay of the words whose effects the definition point at `index` of
/// `block` states, where the statement they belong to does not keep them: an
/// assignment or an expression, a condition, or the header of a control
/// command.
fn effects_call(
    fu: &FunctionUnit,
    block: BlockId,
    index: usize,
    base: u32,
) -> Option<ProjectionCall<'_>> {
    use crate::ir::WordEffectsHost;

    let body = fu.cfg.blocks.get(&block)?;
    let point = &body.statements[index];
    let condition = point.synthetic_marker() == Some(crate::ir::SyntheticMarker::Condition);
    let host = point.word_effects_host();
    if host.is_none() && !condition {
        return None;
    }
    if matches!(point, Statement::Call { defs, .. } if defs.is_empty()) {
        return None;
    }
    let span = fu.abs_span(point.span());
    if span.is_empty() || crate::carried::is_carried(span) {
        return None;
    }
    let (at, projection) = match (host, body.statements.get(index + 1)) {
        (Some(WordEffectsHost::Dispatch), _) => (index, Projection::Words(span)),
        (Some(WordEffectsHost::Statement), Some(next)) => {
            let has_no_words = matches!(
                next,
                Statement::ExprEval { .. }
                    | Statement::AssignExpr { .. }
                    | Statement::AssignValue { .. }
                    | Statement::Incr { .. }
            );
            if !has_no_words || next.span() != point.span() {
                return None;
            }
            (index + 1, Projection::Source(span))
        }
        (Some(WordEffectsHost::Statement), None) => return None,
        (None, _) => {
            let Some(Terminator::Branch {
                condition,
                condition_base: Some(start),
                ..
            }) = &body.terminator
            else {
                return None;
            };
            (usize::MAX, Projection::Condition(condition, base + start))
        }
    };
    let before = body.statements[..index]
        .iter()
        .rev()
        .take_while(|stmt| stmt.synthetic_marker().is_some() && stmt.span() == point.span())
        .count();
    Some(ProjectionCall {
        block,
        index: i32::try_from(at).unwrap_or(-1),
        tokens: None,
        args: Cow::Borrowed(&[]),
        projection,
        prelude: index - before..index + 1,
    })
}

/// What the replays of a function's ordered scripts say of its other reads.
#[derive(Default)]
pub(super) struct Replays {
    /// The calls whose own reads the replay reported.
    pub projected: FxHashSet<(BlockId, i32)>,
    /// The places each script that a constraint cannot skip leaves.
    completed: Vec<((BlockId, i32), Facts)>,
    /// The links the scripts left in the frame.
    links: Links,
    /// What each host leaves, for [`Replayed::unset_since_data`].
    pub replayed: Replayed,
}

impl Replays {
    /// Whether a replay reported the reads of the `return` that ends `block`.
    pub fn reported_return(&self, fu: &FunctionUnit, block: BlockId) -> bool {
        fu.cfg.blocks.get(&block).is_some_and(|body| {
            let returned = body.terminator.as_ref().and_then(Terminator::span);
            (0..).zip(&body.statements).any(|(index, statement)| {
                returned == Some(statement.span()) && self.projected.contains(&(block, index))
            })
        })
    }

    /// Records what the scripts of the call at `at` leave.
    fn complete(&mut self, at: (BlockId, i32), facts: &Facts, guarded: bool) {
        let mut left = facts.links.clone();
        if guarded {
            left.join(&self.links);
        } else {
            self.completed.push((at, facts.clone()));
        }
        self.links = left;
    }

    /// Whether a script on every path to `at` of the root frame bound `name`,
    /// which no statement there binds or unsets and no other script may unset.
    /// The host may skip a script, so this is a possible binding, not a proof.
    pub fn may_have_bound(
        &self,
        fu: &FunctionUnit,
        registry: &CommandRegistry,
        killed: &FxHashSet<(String, Version)>,
        (block, index): (BlockId, i32),
        (name, version): (&str, Version),
    ) -> bool {
        if self.links.contains(name)
            || self
                .links
                .may_have_written(fu, registry, (block, index), name)
        {
            return true;
        }
        let written = |name: &str, version: Version| {
            let symbol = fu.ssa.var_symbol(name);
            symbol.is_some_and(|symbol| fu.ssa.binding_version(symbol, version) != 0)
        };
        let version_there = |name: &str| version_before(fu, (block, index), name);
        // The other spelling of a root variable.
        let twin = |name: &str| {
            let other = name.strip_prefix("::").map(str::to_owned);
            other.unwrap_or_else(|| format!("::{name}"))
        };
        let array_unset = crate::naming::split_element_ref(name).is_some_and(|(array, _)| {
            [array.to_owned(), twin(array)].into_iter().any(|array| {
                let version = version_there(&array);
                killed.contains(&(array, version))
            })
        });
        let twin = twin(name);
        if !fu.cfg.in_root_frame()
            || self.completed.is_empty()
            || written(name, version)
            || written(&twin, version_there(&twin))
            || array_unset
        {
            return false;
        }
        // A script that may write any name, or any element of its array, may
        // have bound this one.
        let may_bind = |facts: &Facts| match facts.leave(name, false) {
            EarlierScript::Binds => true,
            EarlierScript::Unknown => facts.opaque || facts.wrote_unknown_element(name),
            _ => false,
        };
        let unbinds = |facts: &Facts| facts.leave(name, false) == EarlierScript::Unbinds;
        let mut ends = self.completed.iter().filter(|(_, facts)| may_bind(facts));
        !self.completed.iter().any(|(_, facts)| unbinds(facts))
            && ends.any(|&((from, at), _)| {
                if from == block {
                    index < 0 || at < index
                } else {
                    !reaches_without(fu, block, from)
                }
            })
    }
}

/// The version of `name` that reaches statement `index` of `block`.
pub(super) fn version_before(
    fu: &FunctionUnit,
    (block, index): (BlockId, i32),
    name: &str,
) -> Version {
    let (Some(symbol), Some(body), Ok(index)) = (
        fu.ssa.var_symbol(name),
        fu.ssa.blocks.get(&block),
        usize::try_from(index),
    ) else {
        return 0;
    };
    body.statements[..index]
        .iter()
        .rev()
        .find_map(|statement| statement.defs.get(&symbol))
        .or_else(|| body.entry_versions.get(&symbol))
        .copied()
        .unwrap_or_default()
}

/// Whether an executable path reaches `to` without entering `avoided`.
fn reaches_without(fu: &FunctionUnit, to: BlockId, avoided: BlockId) -> bool {
    let mut seen = FxHashSet::default();
    let mut work = vec![fu.ssa.entry];
    while let Some(block) = work.pop() {
        if block == avoided || !seen.insert(block) {
            continue;
        }
        if block == to {
            return true;
        }
        let edges = fu.sccp.executable_edges.iter();
        work.extend(edges.filter(|(from, _)| *from == block).map(|(_, to)| *to));
    }
    false
}

/// The commands the document declares, by absolute name.
fn declared_heads(analyser: &Analyser, registry: &CommandRegistry) -> FxHashSet<String> {
    analyser
        .command_surface(registry)
        .declared_names()
        .map(|name| qualify("::", name))
        .collect()
}

/// Sort `calls` as they run: a block's scripts see those of the blocks before it.
fn sort_in_execution_order(fu: &FunctionUnit, calls: &mut [ProjectionCall<'_>]) {
    let order: FxHashMap<BlockId, usize> = crate::cell_reads::rpo(&fu.cfg)
        .into_iter()
        .zip(0..)
        .collect();
    calls.sort_unstable_by_key(|call| {
        (
            order.get(&call.block),
            call.block,
            call.index < 0,
            call.index,
        )
    });
}

pub(super) fn collect(
    analyser: &Analyser,
    fu: &FunctionUnit,
    frame: &ReadFrame<'_>,
    proven: &ReadFacts,
    first: &mut std::collections::HashMap<String, Span>,
) -> Replays {
    let projected = Replays::default();
    let Some(registry) = analyser.registry.as_deref() else {
        return projected;
    };
    if fu.tier != AnalysisTier::Deep {
        return projected;
    }
    let Ok(base) = u32::try_from(fu.base_offset) else {
        return projected;
    };
    let declared_heads = declared_heads(analyser, registry);
    let made = statement_links(fu, registry);
    let (calls, host_count) =
        projection_calls(analyser, registry, &declared_heads, fu, frame, base, &made);
    // Other selected scripts may have installed a trace beyond this replay.
    let trace_possible = !frame.initial_global
        || frame.trace_evidence != TraceEvidence::TopLevelTraceFree
        || host_count != 1;
    let hosts = Hosts {
        analyser,
        registry,
        declared_heads: &declared_heads,
        fu,
        frame,
        base,
        calls: &calls,
        host_count,
        trace_possible,
        proven,
        made,
        loops: calls
            .iter()
            .filter(|call| matches!(call.projection, Projection::Phases(_)))
            .map(|call| {
                (
                    call.block,
                    HostLoop::around(fu, call.block, analyser.lexer_config().escapes),
                )
            })
            .collect(),
    };
    // A loop's earlier pass may bind what a later one reads, so what the
    // scripts leave is needed before their reads are.
    let mut rebound = FxHashMap::default();
    if hosts.loops.values().any(HostLoop::repeats) {
        let mut unread = std::collections::HashMap::new();
        let (_, replayed) = hosts.replay(None, &mut unread);
        for (&block, around) in &hosts.loops {
            rebound.insert(block, around.rebinds(fu, frame, &replayed));
        }
    }
    let (mut projected, replayed) = hosts.replay(Some(&rebound), first);
    projected.replayed = replayed;
    projected
}

/// Each read of a function, with whether it finds its variable bound where only
/// reading a loop pass by pass, or a `trap`, shows that.
#[derive(Default)]
pub(super) struct SettledReads(Vec<LoggedRead>);

/// One read of a script, in the order the scripts run.
struct LoggedRead {
    name: String,
    span: Span,
    /// Whether it finds a place of [`ReadOrder::settled`] bound.
    bound: bool,
    /// Whether the first run is certain to fail here, as the script itself unset
    /// the variable.
    gone: bool,
}

impl SettledReads {
    /// Whether every read of `name` in `within` finds it bound.
    pub(super) fn has(&self, name: &str, within: Span) -> bool {
        let mut reads = (self.0.iter())
            .filter(|read| {
                read.name == name
                    && within.start() <= read.span.start()
                    && read.span.end() <= within.end()
            })
            .peekable();
        reads.peek().is_some() && reads.all(|read| read.bound)
    }

    /// The reads of variables that the function itself has unset.
    pub(super) fn gone(&self) -> impl Iterator<Item = (&str, Span)> {
        let gone = self.0.iter().filter(|read| read.gone);
        gone.map(|read| (read.name.as_str(), read.span))
    }

    /// Reads the code at `text`, the whole of `fu`, in order.
    pub(super) fn of(
        analyser: &Analyser,
        fu: &FunctionUnit,
        frame: &ReadFrame<'_>,
        text: Span,
    ) -> Option<Self> {
        let registry = analyser.registry.as_deref()?;
        let source = analyser.source.get(text.as_range())?;
        if source.len() > MOST_SETTLED_TEXT || frame.trace_evidence == TraceEvidence::Possible {
            return None;
        }
        let map = analyser.cached_source_map();
        let declared_heads = declared_heads(analyser, registry);
        let mut reads = Reads {
            analyser,
            defined: DefinedHere::default(),
            registry,
            fu,
            declared_heads: &declared_heads,
            execution_namespace: frame.execution_namespace,
            command_mutations: frame.command_mutations,
            map: &map,
            entry: &|_| Existence::Pending,
            entries: RefCell::default(),
            first: &mut std::collections::HashMap::new(),
            complete: true,
            may_have_trace: false,
            unbind_evidence: UnbindEvidence::TraceFree,
            traced: false,
            work_left: source.len().saturating_mul(8),
            guards: &Guards::new(analyser, registry, frame),
            rebinds: &|_| false,
            guard: None,
            order: ReadOrder::default(),
            caught: None,
            around: Around::default(),
        };
        let mut flow = Flow::continuing(Facts {
            links: Links::new(fu.cfg.in_root_frame()),
            ..Facts::default()
        });
        reads.script(source, text.start(), &mut flow, 0);
        reads.complete.then_some(Self(reads.order.log))
    }
}

/// What each replayed host leaves, and whether a constraint may skip it.
#[derive(Default)]
pub(super) struct Replayed(FxHashMap<(BlockId, usize), (Facts, bool)>);

impl Replayed {
    fn record(&mut self, (block, index): (BlockId, i32), facts: &Facts, guarded: bool) {
        if let Ok(index) = usize::try_from(index) {
            self.0.insert((block, index), (facts.clone(), guarded));
        }
    }

    /// Whether an earlier host of the block may have unset `name`, with no
    /// script that is run-time data between it and `index`.
    pub(super) fn unset_since_data(
        &self,
        unseen: crate::unseen_effects::UnseenView<'_>,
        (block, index): (BlockId, i32),
        name: &str,
    ) -> bool {
        let place = usize::try_from(index).unwrap_or(usize::MAX);
        let unset = self.0.iter().filter(|&(&(host, at), (facts, guarded))| {
            host == block && at < place && facts.leave(name, *guarded) == EarlierScript::Unbinds
        });
        let last = unset.map(|(&(_, at), _)| at).max();
        last.is_some_and(|at| !unseen.writes_by_name_between(name, block, at..place))
            && !unseen.may_write_an_unplaced_name_before(block, index)
    }
}

/// The loops around a host, which run its scripts more than once.
#[derive(Default)]
struct HostLoop {
    blocks: FxHashSet<BlockId>,
    /// The first value of each variable only a loop command sets.
    first_values: FxHashMap<String, String>,
}

impl HostLoop {
    fn around(fu: &FunctionUnit, host: BlockId, escapes: EscapeSyntax) -> Self {
        let walk = |from: BlockId, forward: bool| {
            let mut seen = FxHashSet::default();
            let mut work = vec![from];
            while let Some(at) = work.pop() {
                for &(source, target) in &fu.sccp.executable_edges {
                    let (near, far) = if forward {
                        (source, target)
                    } else {
                        (target, source)
                    };
                    if near == at && seen.insert(far) {
                        work.push(far);
                    }
                }
            }
            seen
        };
        let after = walk(host, true);
        if !after.contains(&host) {
            return Self::default();
        }
        let before = walk(host, false);
        let mut around = Self {
            blocks: after.intersection(&before).copied().collect(),
            ..Self::default()
        };
        around.first_values = around.loop_values(fu, escapes);
        around
    }

    fn repeats(&self) -> bool {
        !self.blocks.is_empty()
    }

    fn loop_values(&self, fu: &FunctionUnit, escapes: EscapeSyntax) -> FxHashMap<String, String> {
        let mut found = FxHashMap::default();
        for statement in self
            .blocks
            .iter()
            .filter_map(|block| fu.cfg.blocks.get(block))
            .flat_map(|block| &block.statements)
        {
            let Statement::Call {
                args,
                defs,
                foreach_groups: Some(groups),
                tokens: Some(tokens),
                ..
            } = statement
            else {
                continue;
            };
            let mut names = defs.iter();
            for (index, (&size, list)) in groups.iter().zip(args).enumerate() {
                let group: Vec<_> = names.by_ref().take(size).collect();
                if !tokens.arg_is_braced_literal(index) {
                    continue;
                }
                let Ok(values) = tcl_syntax::list::split_list_in(list, escapes) else {
                    continue;
                };
                found.extend(
                    group
                        .into_iter()
                        .cloned()
                        .zip(values.into_iter().map(Cow::into_owned)),
                );
            }
        }
        let writes = |name: &str| {
            let symbol = fu.ssa.var_symbol(name);
            let statements = fu.ssa.blocks.values().flat_map(|block| &block.statements);
            statements
                .filter(|statement| {
                    symbol.is_some_and(|symbol| statement.defs.contains_key(&symbol))
                })
                .count()
        };
        found.retain(|name, _| writes(name) == 1);
        found
    }

    /// The names a pass of the loops leaves bound, or `None` where a script
    /// may bind any.
    fn rebinds(
        &self,
        fu: &FunctionUnit,
        frame: &ReadFrame<'_>,
        replayed: &Replayed,
    ) -> Option<FxHashSet<String>> {
        let mut bound = FxHashSet::default();
        let mut unbound = FxHashSet::default();
        for block in &self.blocks {
            let Some(body) = fu.ssa.blocks.get(block) else {
                continue;
            };
            for (&symbol, &version) in body.statements.iter().flat_map(|entry| &entry.defs) {
                let key = (fu.ssa.var_name(symbol).to_owned(), version);
                if frame.supp.killed.contains(&key) {
                    unbound.insert(key.0);
                } else {
                    bound.insert(key.0);
                }
            }
        }
        let scripts = replayed
            .0
            .iter()
            .filter(|((block, _), _)| self.blocks.contains(block));
        for (_, (facts, _)) in scripts {
            if facts.opaque {
                return None;
            }
            for name in &facts.written {
                match facts.leave(name, false) {
                    EarlierScript::Binds => bound.insert(name.clone()),
                    _ => unbound.insert(name.clone()),
                };
            }
        }
        bound.retain(|name| !unbound.contains(name));
        Some(bound)
    }
}

/// The calls of one function whose scripts are replayed.
struct Hosts<'a> {
    analyser: &'a Analyser,
    registry: &'a CommandRegistry,
    declared_heads: &'a FxHashSet<String>,
    fu: &'a FunctionUnit,
    frame: &'a ReadFrame<'a>,
    base: u32,
    /// In execution order.
    calls: &'a [ProjectionCall<'a>],
    host_count: usize,
    trace_possible: bool,
    /// What the straight-line start of the function proves of linked names.
    proven: &'a ReadFacts,
    /// The links the function's own statements make.
    made: Vec<((BlockId, i32), Links)>,
    loops: FxHashMap<BlockId, HostLoop>,
}

/// The names the loops around each block bind; `None` for any name.
type Rebound = FxHashMap<BlockId, Option<FxHashSet<String>>>;

fn rebinds_in(bound: Option<&Rebound>, block: BlockId, name: &str) -> bool {
    bound.is_none_or(|bound| {
        bound
            .get(&block)
            .is_some_and(|names| names.as_ref().is_none_or(|names| names.contains(name)))
    })
}

impl Hosts<'_> {
    /// The links in force at a host: those the scripts before it `left`, and
    /// those the function's own statements made. Only a `selected` script has
    /// evidence of the global variables they reach.
    fn links_at(&self, left: &Links, at: (BlockId, i32), selected: bool) -> Links {
        let mut links = left.clone();
        for (_, link) in self.made.iter().filter(|(made, _)| may_follow(*made, at)) {
            if selected {
                links.follow(link);
            } else {
                links.follow(&link.within_frame());
            }
        }
        links
    }

    /// Whether the scripts that the guard `later` admits run only where those
    /// of `earlier` did: it names the same constraints, and maybe more, and
    /// nothing between the two but another guard mentions one of them.
    fn admits_both(&self, earlier: Span, later: Span) -> bool {
        let plain = |c: char| c.is_ascii_alphanumeric() || "_.- ".contains(c);
        let text = |from: u32, to: u32| self.analyser.source.get(from as usize..to as usize);
        let names = |guard: Span| -> Option<FxHashSet<&str>> {
            let text = text(guard.start(), guard.end())?;
            let text = text.trim_matches(['{', '}', '"', ' ']);
            text.chars()
                .all(plain)
                .then(|| text.split_whitespace().collect())
        };
        let (Some(before), Some(own)) = (names(earlier), names(later)) else {
            return false;
        };
        let mut guards: Vec<Span> = (self.calls.iter())
            .filter_map(|call| call.guard(self.base))
            .filter(|guard| guard.start() > earlier.end() && guard.end() < later.start())
            .collect();
        guards.sort_unstable_by_key(|guard| guard.start());
        let mut from = earlier.end();
        let mut between = Vec::new();
        for guard in guards.into_iter().chain([later]) {
            between.extend(text(from, guard.start()));
            from = guard.end();
        }
        before.is_subset(&own)
            && earlier.end() <= later.start()
            && !(between.iter())
                .flat_map(|text| text.split(|c| !plain(c) || c == ' '))
                .any(|word| before.contains(word))
    }

    /// Whether a script before the one that `guard` admits left `name` for it.
    fn inherits(&self, inherited: &ScriptBindings, guard: Option<Span>, name: &str) -> bool {
        inherited.get(name).is_some_and(|earlier| {
            earlier.is_none_or(|earlier| guard.is_some_and(|own| self.admits_both(earlier, own)))
        })
    }

    /// Whether another script, or one in another frame, may have bound `name`
    /// for the host at `at`.
    fn bound_elsewhere(
        &self,
        projected: &Replays,
        guards: &Guards<'_>,
        at: (BlockId, i32),
        name: &str,
    ) -> bool {
        let (fu, supp) = (self.fu, &self.frame.supp);
        let version = supp.made_here(&fu.ssa, name, version_before(fu, at, name));
        projected.may_have_bound(fu, self.registry, &supp.killed, at, (name, version))
            || (version == 0 && guards.script_elsewhere_may_set(fu, at, name))
            || guards.caught_link_may_set(fu, at, name)
    }

    /// The names the script `prior` left for the host at `at`.
    fn inherited(
        &self,
        prior: Option<&(BlockId, i32, ScriptBindings)>,
        at: (BlockId, i32),
    ) -> ScriptBindings {
        prior.map_or_else(ScriptBindings::default, |prior| {
            prior_script_writes(self.analyser, self.fu, self.registry, at, prior)
        })
    }

    /// Where only the bodies in its words need an order, keep the reads that
    /// `call`'s own words make of a name a body beside them writes, where the
    /// name is unset when the call begins.
    fn keep_reads_beside_bodies(
        &self,
        found: &mut std::collections::HashMap<String, Span>,
        call: &ProjectionCall<'_>,
        entry: &dyn Fn(&str) -> Existence,
    ) {
        if !matches!(call.projection, Projection::BodyWrites) {
            return;
        }
        let Self { registry, base, .. } = *self;
        let statement = usize::try_from(call.index)
            .ok()
            .and_then(|index| self.fu.cfg.blocks.get(&call.block)?.statements.get(index));
        let Some(statement) = statement else {
            found.clear();
            return;
        };
        let embedded = crate::ir_helpers::evaluated_command_substitutions(statement, registry);
        let written: FxHashSet<String> = embedded
            .all_commands()
            .enumerate()
            .filter(|(position, _)| embedded.is_in_body(*position))
            .flat_map(|(_, words)| written_by(words, registry))
            .collect();
        let mut own = FxHashSet::default();
        for word in call.args.iter() {
            self.substituted_variables(word, base, &mut own, 0);
        }
        found.retain(|name, span| {
            own.contains(&span.start())
                && written.contains(name)
                && entry(name) == Existence::Unbound
        });
    }

    /// Where `word` substitutes a variable, itself or in its brackets, but not
    /// in a script that a command there runs.
    fn substituted_variables(
        &self,
        word: &WordExpr,
        base: u32,
        out: &mut FxHashSet<u32>,
        depth: u32,
    ) {
        match word {
            WordExpr::Expand { word, .. } => self.substituted_variables(word, base, out, depth),
            WordExpr::Variable { source, .. } => {
                out.insert(base + source.span.start());
            }
            WordExpr::CommandSubstitution { source, spelling } => {
                self.bracketed_variables(spelling, base + source.span.start(), out, depth);
            }
            WordExpr::Template { parts, .. } => {
                for part in parts {
                    match part {
                        WordPart::Variable { source, .. } => {
                            out.insert(base + source.span.start());
                        }
                        WordPart::CommandSubstitution { source, spelling } => {
                            self.bracketed_variables(
                                spelling,
                                base + source.span.start(),
                                out,
                                depth,
                            );
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    /// The same for the commands of the bracket `spelling`, which starts at `start`.
    fn bracketed_variables(
        &self,
        spelling: &str,
        start: u32,
        out: &mut FxHashSet<u32>,
        depth: u32,
    ) {
        let script = (spelling.strip_prefix('[')).and_then(|text| text.strip_suffix(']'));
        let Some(script) = script.filter(|_| !MAX_BRACKET_TEXT_DEPTH.exceeded(depth)) else {
            return;
        };
        let (start, config) = (start + 1, self.analyser.lexer_config());
        let document = self.analyser.cached_source_map();
        let map = map_of(&document, script, start);
        for command in segment_commands_with_offset_and_config(script, start, config) {
            for word in &CommandTokens::from_segmented(&map, config, &command).word_exprs {
                self.substituted_variables(word, 0, out, depth + 1);
            }
        }
    }

    /// Whether a script that is run-time data may have set `name` before `at`,
    /// after what the hosts in `replayed` leave.
    fn data_may_have_set(&self, at: (BlockId, i32), name: &str, replayed: &Replayed) -> bool {
        let code = crate::unseen_effects::FunctionCode {
            cfg: &self.fu.cfg,
            ssa: &self.fu.ssa,
            registry: self.registry,
            executable: self.frame.considered,
        };
        let unseen = self.frame.unseen;
        unseen.may_supply_by_name(name, at, &code) && !replayed.unset_since_data(unseen, at, name)
    }

    /// Replays every host. `rebound` holds the names the loops around each
    /// block bind; without it, every name counts as one.
    fn replay(
        &self,
        rebound: Option<&Rebound>,
        first: &mut std::collections::HashMap<String, Span>,
    ) -> (Replays, Replayed) {
        let Self {
            analyser,
            registry,
            declared_heads,
            fu,
            frame,
            base,
            ..
        } = *self;
        let map = analyser.cached_source_map();
        let guards = Guards::new(analyser, registry, frame);
        let mut projected = Replays {
            links: Links::new(fu.cfg.in_root_frame()),
            ..Replays::default()
        };
        let mut previous = None;
        let mut replayed = Replayed::default();
        let mut traced =
            frame.trace_evidence == TraceEvidence::Possible || self.host_count > self.calls.len();
        for call in self.calls {
            let (at @ (block, index), projection) = ((call.block, call.index), call.projection);
            let selected_script = matches!(projection, Projection::Phases(_));
            let inherited = self.inherited(previous.as_ref().filter(|_| selected_script), at);
            let own_guard = call.guard(base);
            let links = self.links_at(&projected.links, at, selected_script);
            let entry = |name: &str| {
                if let Some(fact) = self.proven.at(fu.cfg.block_name(block), index, name) {
                    return fact;
                }
                let fact = call.entry_existence(analyser, fu, frame, registry, name, &replayed);
                if matches!(fact, Existence::Unbound | Existence::MayBound)
                    && (self.data_may_have_set(call.start(), name, &replayed)
                        || self.inherits(&inherited, own_guard, name)
                        || links.may_have_written(fu, registry, call.start(), name)
                        || (selected_script && self.bound_elsewhere(&projected, &guards, at, name)))
                {
                    Existence::Pending
                } else {
                    fact
                }
            };
            let around = self.loops.get(&block).filter(|_| selected_script);
            let repeats = around.is_some_and(HostLoop::repeats);
            let rebinds = |name: &str| repeats && rebinds_in(rebound, block, name);
            let values = around.map_or_default(|around| around.first_values.clone());
            let mut ordered = std::collections::HashMap::new();
            let (may_have_trace, unbind_evidence) =
                call.trace_evidence(self.trace_possible, frame.trace_evidence, self.host_count);
            let mut reads = Reads {
                analyser,
                defined: DefinedHere::default(),
                registry,
                fu,
                declared_heads,
                execution_namespace: frame.execution_namespace,
                command_mutations: frame.command_mutations,
                map: &map,
                entry: &entry,
                entries: RefCell::default(),
                first: &mut ordered,
                complete: true,
                may_have_trace,
                unbind_evidence,
                traced,
                work_left: call.work(),
                guards: &guards,
                rebinds: &rebinds,
                guard: None,
                order: ReadOrder::default(),
                caught: None,
                around: Around {
                    repeats: self.loops.get(&block).is_some_and(HostLoop::repeats),
                    ..Around::default()
                },
            };
            let flow = call.replay(&mut reads, (links.clone(), values), base);
            traced |= reads.traced || flow.is_none();
            if flow.is_some() {
                self.keep_reads_beside_bodies(&mut ordered, call, &entry);
                keep_first(first, ordered);
            }
            let whole = !matches!(projection, Projection::BodyWrites);
            if let Some(flow) = flow.filter(|_| whole) {
                projected.projected.insert((block, index));
                if let Projection::Phases(phases) = projection {
                    if let Some(facts) = &flow.normal {
                        let guarded = phases.guard.is_some();
                        projected.complete((block, index), facts, guarded);
                        replayed.record((block, index), facts, guarded);
                    }
                    let certain = flow.normal.filter(Facts::is_certain);
                    let writes = |facts| completed_script_writes(inherited, facts, own_guard);
                    previous = certain.map(|facts| (block, index, writes(facts)));
                }
            } else if selected_script {
                previous = None;
            }
        }
        (projected, replayed)
    }
}

/// `name` without the marker of the global namespace, where test scripts run.
fn globalless(name: &str) -> &str {
    name.strip_prefix("::").unwrap_or(name)
}

fn keep_first(
    first: &mut std::collections::HashMap<String, Span>,
    found: std::collections::HashMap<String, Span>,
) {
    for (name, span) in found {
        let prior = first.entry(name).or_insert(span);
        if span.start() < prior.start() {
            *prior = span;
        }
    }
}

/// The ordered scripts can supply a place to a later call in the same
/// block. An intervening write supersedes the earlier script's effect.
fn prior_script_writes(
    analyser: &Analyser,
    fu: &FunctionUnit,
    registry: &CommandRegistry,
    (block, index): (BlockId, i32),
    (prior_block, prior_index, names): &(BlockId, i32, ScriptBindings),
) -> ScriptBindings {
    if block != *prior_block {
        return ScriptBindings::default();
    }
    let from = usize::try_from(prior_index + 1).expect("projection index");
    let to = usize::try_from(index).expect("projection index");
    let statements = &fu.ssa.blocks[&block].statements;
    let host = statements[from - 1].statement.span();
    // The effects lowering gives the host itself, whose replay says more
    // (#3146).
    let own = statements[from..to]
        .iter()
        .take_while(|entry| {
            entry.statement.synthetic_marker().is_some() && entry.statement.span() == host
        })
        .count();
    let between = &statements[from + own..to];
    names
        .iter()
        .filter(|(name, _)| {
            let base =
                crate::naming::split_element_ref(name).map_or(name.as_str(), |(base, _)| base);
            between.iter().all(|statement| {
                !statement.defs.keys().any(|&symbol| {
                    let written = fu.ssa.var_name(symbol);
                    let written = if fu.cfg.in_root_frame() {
                        crate::naming::root_variable_spelling(written)
                    } else {
                        written
                    };
                    written == name.as_str() || written == base
                }) && !crate::sccp::may_clobber_existence(
                    &statement.statement,
                    (&fu.ssa, &fu.cfg),
                    registry,
                    analyser.lexer_config(),
                    (name, Existence::Bound(BindingKind::Either)),
                )
            })
        })
        .map(|(name, guard)| (name.clone(), *guard))
        .collect()
}

/// The names the scripts of earlier hosts bound, each with the guard that may
/// have skipped them.
type ScriptBindings = FxHashMap<String, Option<Span>>;

fn completed_script_writes(
    mut earlier: ScriptBindings,
    facts: Facts,
    guard: Option<Span>,
) -> ScriptBindings {
    earlier.retain(|name, _| {
        // `incr n` leaves an unproven place unproven.
        let kept = facts.places.get(name) == Some(&Existence::Pending)
            && !facts.unbound.contains(globalless(name));
        (kept || !facts.written.contains(name))
            && crate::naming::split_element_ref(name)
                .is_none_or(|(array, _)| !facts.written.contains(array))
    });
    for name in facts.written {
        if matches!(facts.places.get(&name), Some(Existence::Bound(_))) {
            earlier.entry(name).or_insert(guard);
        }
    }
    earlier
}

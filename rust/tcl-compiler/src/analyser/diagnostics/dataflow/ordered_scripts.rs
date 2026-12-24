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

use rustc_hash::{FxHashMap, FxHashSet};
use std::borrow::Cow;
use tcl_core_types::Code;
use tcl_lexer::{SourceMap, Span, Token, TokenType, word_parts};
use tcl_registry::registry::{ExactInvocationCompletion, InvocationCompletionKnowledge};
use tcl_registry::spec::OrderedCallerScripts;
use tcl_registry::value_transfer::{AnalysisTier, BindingKind, DomainFact, Existence, FactView};
use tcl_registry::{
    ArgRole, BodyKind, ClausePlan, ClauseTiming, CommandRegistry, InterpreterScope,
    InvocationArguments, InvocationWord, InvocationWords, ResolvedInvocation, ScriptTiming, Traits,
};

use super::ordered_guards::Guards;
use super::read_verdict::{EarlierScript, OrderedEntry, ReadFrame, TraceEvidence};
use crate::analyser::bounds_checks::loop_termination_candidate;
use crate::analyser::state::Analyser;
use crate::cfg::BlockId;
use crate::compilation_unit::FunctionUnit;
use crate::depth_guard::MAX_BRACKET_TEXT_DEPTH;
use crate::expr_ast::{ExprNode, UnaryOp};
use crate::ir::{CommandTokens, Statement, WordExpr, WordPart};
use crate::naming::{bareword_resolution_candidates, qualify};
use crate::realm::HeadVerdict;
use crate::registry_invocation::effective_invocation_word;
use crate::segmenter::segment_commands_with_offset_and_config;
use crate::ssa::Version;
use crate::tcl_expr_eval::{
    ConditionReading, EdgeFacts, EnvValue, PlaceFact, condition_edge_facts,
    eval_tcl_expr_with_policy,
};

/// `array unset`: may take elements from the array it names, and binds nothing.
pub(super) const ARRAY_REDUCTION: Traits =
    Traits::CONDITIONAL_VARIABLE_WRITE.union(Traits::FIRE_AND_FORGET_TEARDOWN);

#[derive(Clone, Default)]
struct Facts {
    places: FxHashMap<String, Existence>,
    written: FxHashSet<String>,
    /// Names a command unbound and nothing has written since, whatever a
    /// variable trace may have done about it.
    unbound: FxHashSet<String>,
    /// The literal each place was last given.
    values: FxHashMap<String, String>,
    /// The arrays that hold no element but those in `places`.
    whole: FxHashSet<String>,
    opaque: bool,
    dispatch_uncertain: bool,
    /// The scripts run in the root frame, where `x` and `::x` are one place.
    root: bool,
}

impl Facts {
    /// The spelling `name` is kept under.
    fn place<'n>(&self, name: &'n str) -> &'n str {
        if self.root {
            crate::naming::root_variable_spelling(name)
        } else {
            name
        }
    }

    fn widen_places(&mut self) {
        self.places.clear();
        self.written.clear();
        self.unbound.clear();
        self.values.clear();
        self.whole.clear();
        self.opaque = true;
    }

    fn unbind(&mut self, name: &str, fact: Existence) {
        self.write(name.to_owned(), fact);
        self.unbound.insert(globalless(name).to_owned());
    }

    /// Whether some path unset `name`, or the array it is an element of, and
    /// has not written that name since.
    fn unset_on_some_path(&self, name: &str) -> bool {
        let array = crate::naming::split_element_ref(name).map(|(array, _)| array);
        [Some(name), array]
            .into_iter()
            .flatten()
            .any(|name| self.unbound.contains(globalless(name)))
    }

    /// What these facts, once their script has completed, leave of `name` as
    /// it was before. A `guarded` script may not have run.
    fn leave(&self, name: &str, guarded: bool) -> EarlierScript {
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
        let fact = exact.or_else(|| base.and_then(place));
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

    /// Whether a write named `name`, or the array it is an element of.
    fn wrote(&self, name: &str) -> bool {
        let array = crate::naming::split_element_ref(name).map(|(array, _)| array);
        let place = |name: &str| {
            self.written
                .iter()
                .any(|w| globalless(w) == globalless(name))
        };
        place(name) || array.is_some_and(place)
    }

    fn write(&mut self, name: String, fact: Existence) {
        use crate::naming::split_element_ref;
        let name = match self.place(&name) {
            place if place.len() < name.len() => place.to_owned(),
            _ => name,
        };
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
        self.values.remove(&name);
        self.written.insert(name.clone());
        self.places.insert(name, fact);
    }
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
}

/// Where the paths through an expression meet.
#[derive(Default)]
struct ExpressionPaths<'e> {
    ternaries: Vec<(Option<Facts>, Option<Facts>)>,
    /// The facts where each open `&&` or `||` skips its right side.
    skipped: Vec<Option<Facts>>,
    /// The last `&&` or `||` read, with the facts where it holds and where not.
    split: Option<(&'e ExprNode, [Option<Facts>; 2])>,
    /// The end of the script of the last operand, where that is a `catch`.
    caught: Option<Facts>,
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

struct Reads<'a> {
    analyser: &'a Analyser,
    registry: &'a CommandRegistry,
    declared_heads: &'a FxHashSet<String>,
    execution_namespace: &'a str,
    command_mutations: Option<&'a crate::command_binding::ModuleCommandMutations>,
    map: &'a SourceMap<'a>,
    entry: &'a dyn Fn(&str) -> Existence,
    first: &'a mut std::collections::HashMap<String, Span>,
    complete: bool,
    may_have_trace: bool,
    unbind_evidence: UnbindEvidence,
    work_left: usize,
    guards: &'a Guards<'a>,
    /// The guard of the scripts being replayed.
    guard: Option<Span>,
    /// [`Facts::root`].
    root: bool,
    /// The facts at the end of the last `catch` script, where it completed, and
    /// the depth of that `catch`.
    caught: Option<(u32, Facts)>,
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
    fn at(&self, facts: &Facts, name: &str) -> Existence {
        let place = facts.place(name);
        if let Some(&fact) = facts.places.get(place) {
            return fact;
        }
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
        match ((self.entry)(name), self.guard) {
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
        let places = names
            .into_iter()
            .map(|name| {
                let before = self.at(current, name);
                let after = self.at(&incoming, name);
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
        current
            .values
            .retain(|name, value| incoming.values.get(name) == Some(value));
        current.whole.retain(|array| incoming.whole.contains(array));
        *current = Facts {
            places,
            written: std::mem::take(&mut current.written),
            unbound: std::mem::take(&mut current.unbound),
            values: std::mem::take(&mut current.values),
            whole: std::mem::take(&mut current.whole),
            opaque: current.opaque || incoming.opaque,
            dispatch_uncertain: current.dispatch_uncertain || incoming.dispatch_uncertain,
            root: current.root,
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
                    let place = facts.place(place).to_owned();
                    facts.places.insert(place, *expected);
                }
                _ => {}
            }
        }
    }

    fn read(&mut self, flow: &mut Flow, name: &str, span: Span) {
        let Some(facts) = flow.normal.as_ref() else {
            return;
        };
        let fact = self.at(facts, name);
        // Code the module cannot see is taken to set a global by its full name,
        // unless the script itself unset it on some path.
        let shared =
            tcl_syntax::naming::is_qualified(name.as_bytes()) && !facts.unset_on_some_path(name);
        if fact == Existence::Unbound || (fact == Existence::MayBound && !shared) {
            self.first
                .entry(name.to_owned())
                .and_modify(|first| {
                    if span.start() < first.start() {
                        *first = span;
                    }
                })
                .or_insert(span);
            let failed = flow.normal.clone();
            self.join_completion(flow, Some(Code::Error), failed);
            if fact == Existence::Unbound {
                flow.normal = None;
            }
        }
    }

    fn words(&mut self, words: &[WordExpr], base: u32, flow: &mut Flow, depth: u32) {
        for word in words {
            self.word(word, base, flow, depth);
        }
    }

    fn word(&mut self, word: &WordExpr, base: u32, flow: &mut Flow, depth: u32) {
        match word {
            WordExpr::Variable { source, .. } => {
                self.variable(base + source.span.start(), flow, depth);
            }
            WordExpr::CommandSubstitution { source, spelling } => {
                self.substitution(spelling, base + source.span.start(), flow, depth);
            }
            WordExpr::Template { parts, .. } => {
                for part in parts {
                    match part {
                        WordPart::Variable { source, .. } => {
                            self.variable(base + source.span.start(), flow, depth);
                        }
                        WordPart::CommandSubstitution { source, spelling } => {
                            self.substitution(spelling, base + source.span.start(), flow, depth);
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

    fn substitution(&mut self, spelling: &str, base: u32, flow: &mut Flow, depth: u32) {
        if let Some(script) = spelling
            .strip_prefix('[')
            .and_then(|text| text.strip_suffix(']'))
        {
            self.script(script, base + 1, flow, depth + 1);
        }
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
                        self.script(script, base + start + 1, flow, depth + 1);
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

    fn unknown_script(&self, flow: &mut Flow) {
        if flow.normal.is_some() {
            let unknown = Some(Facts {
                opaque: true,
                dispatch_uncertain: true,
                root: self.root,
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
        for seg in segment_commands_with_offset_and_config(text, base, config) {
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
        let mut paths = ExpressionPaths::default();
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
                            self.substitution(text, base + start, flow, depth);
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
                step => self.meet(step, &mut paths, (base, reading), flow),
            }
            false
        });
        let split = self.split(expr, &mut paths, (base, reading), flow);
        Condition {
            truth: constant_condition(expr, policy),
            first: self.first_truth(expr, policy, flow.normal.as_ref()),
            edges: local_predicate_edges(expr, reading, flow.normal.as_ref()),
            split: Some(split),
        }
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
                    self.refine_caught(&mut halves[half], caught);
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
        policy: crate::tcl_expr_eval::FoldPolicy,
        facts: Option<&Facts>,
    ) -> Option<bool> {
        let facts = facts?;
        if self.unbind_evidence == UnbindEvidence::TracePossible || facts.values.is_empty() {
            return None;
        }
        // The expression may name a root variable either way.
        let twin = |name: &str| {
            facts
                .root
                .then(|| crate::cell_reads::root_twin(name))
                .flatten()
        };
        let env = facts
            .values
            .iter()
            .flat_map(|(name, value)| {
                std::iter::once(name.clone())
                    .chain(twin(name))
                    .map(|name| (name, EnvValue::Str(value.clone())))
            })
            .collect();
        eval_tcl_expr_with_policy(expr, &env, policy).map(|value| value.is_truthy())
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
        let written = if call
            .semantics
            .value
            .semantics()
            .is_some_and(|semantics| semantics.truthy_result_writes_outputs())
        {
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
                facts.write(name.clone(), fact);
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
                    facts.write(name.clone(), outputs.fact);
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
            self.unknown_command(flow);
            return;
        };
        if is_declared_head(self.declared_heads, self.execution_namespace, &lookup) {
            // A declaration can write caller places or run a body that this walk cannot model.
            self.unknown_script(flow);
            return;
        }
        let values = arguments(args);
        let invocation_words =
            InvocationWords::structured(InvocationWord::Literal(&lookup), &values);
        let resolution = self
            .registry
            .resolve_structured_invocation(invocation_words, self.registry.own_surface_query());
        let Some(call) = resolution.resolved() else {
            self.unknown_command(flow);
            return;
        };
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
        self.effects(&call, args, writes, initialises, flow);
        if opaque_body {
            self.unknown_script(flow);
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
                index,
                &elements,
            );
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
            let selected = literal_selection(self.registry, call.canonical_command, &words, None);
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
        for script in scripts.iter().flatten() {
            let mut path = Flow::continuing(entry.clone());
            self.case_script(script, &mut path, depth);
            self.join(&mut flow.normal, path.normal);
            self.join_stopped(flow, path.stopped);
        }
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

        if call.semantics.lowering_hook != Some(tcl_registry::hooks::LoweringHookId::Try) {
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
        let mut protected = Flow {
            normal: flow.normal.take(),
            ..Flow::default()
        };
        self.script_word(&args[shape.body_index], base, &mut protected, depth);
        let mut handled = Flow::default();
        for (code, facts) in completion_paths(protected) {
            let mut caught = false;
            for (index, handler) in handlers.iter().enumerate() {
                if code.is_some_and(|code| chain.misses(index, code)) {
                    continue;
                }
                let mut path = Flow::continuing(facts.clone());
                self.bind_name_lists(call, handler.variable_list_index, &mut path, true);
                let owner = &handlers[chain.owner(index)];
                self.script_word(&args[owner.body_index], base, &mut path, depth);
                self.join(&mut handled.normal, path.normal);
                self.join_stopped(&mut handled, path.stopped);
                if code.is_some_and(|code| chain.takes(index, code)) {
                    caught = true;
                    break;
                }
            }
            if !caught {
                self.join_completion(&mut handled, code, Some(facts));
            }
        }
        for (code, facts) in completion_paths(handled) {
            let mut path = Flow::continuing(facts);
            if let Some(word) = finally {
                self.script_word(word, base, &mut path, depth);
            }
            self.join_completion(flow, code, path.normal);
            self.join_stopped(flow, path.stopped);
        }
        Some(())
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
        let base = tokens.base();
        let list_loop_runs = self.list_loop_runs(call, plan);
        let mut alternative = None;
        let mut loop_condition = Condition::default();
        let mut loop_next = None;
        for clause in &plan.clauses {
            if clause.timing == ClauseTiming::Always {
                Self::widen_conditional_bindings(call, clause, flow);
            }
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
            if condition.truth.or(loop_condition.truth) == Some(false)
                || (clause.timing == ClauseTiming::PerIteration && list_loop_runs == Some(false))
            {
                continue;
            }
            let Some(mut body) = flow.normal.clone().map(Flow::continuing) else {
                break;
            };
            if clause.timing == ClauseTiming::PerIteration {
                Self::assume(&mut body.normal, &loop_condition, true);
                self.bind_loop_names(call, &mut body);
            } else if clause.timing == ClauseTiming::Selected {
                Self::assume(&mut body.normal, &condition, true);
                Self::assume(&mut flow.normal, &condition, false);
                self.bind_name_lists(call, clause.operands(ArgRole::LoopVarList), &mut body, true);
            }
            self.script_word(word, base, &mut body, depth);
            if clause.timing == ClauseTiming::PerIteration {
                let continuing = Self::take_completion(&mut body, Code::Continue);
                let only_continues =
                    continuing.is_some() && body.normal.is_none() && body.stopped.is_empty();
                self.join(&mut body.normal, continuing);
                if let Some(next) = loop_next {
                    self.script_word(next, base, &mut body, depth);
                }
                let breaking = Self::take_completion(&mut body, Code::Break);
                // A repeating-loop proof needs the same continuation on every iteration.
                if only_continues
                    && loop_next.is_none()
                    && condition.truth.or(loop_condition.truth) == Some(true)
                    && self.proves_repetition(call, tokens, word, &body)
                {
                    body.normal = None;
                }
                self.join(&mut body.normal, breaking);
            }
            match clause.timing {
                ClauseTiming::Protected => {
                    if call.semantics.lowering_hook
                        == Some(tcl_registry::hooks::LoweringHookId::Catch)
                    {
                        self.caught = body.normal.clone().map(|facts| (depth, facts));
                    }
                    self.observe_completion(&mut body);
                    flow.normal = body.normal;
                }
                ClauseTiming::Selected => {
                    self.join(&mut alternative, body.normal);
                    self.join_stopped(flow, body.stopped);
                    if condition.truth == Some(true) || clause.is_default {
                        flow.normal = None;
                        break;
                    }
                }
                ClauseTiming::PerIteration => {
                    if list_loop_runs == Some(true)
                        || condition.truth.or(loop_condition.truth) == Some(true)
                    {
                        flow.normal = body.normal;
                    } else {
                        if loop_condition.first != Some(false)
                            && !self.iterates_nothing(call, plan, args, flow.normal.as_ref())
                        {
                            self.assume_a_pass_ran(&mut flow.normal, body.normal.as_ref());
                        }
                        self.refine_existence(&mut flow.normal, &loop_condition.edges.on_false);
                        self.join(&mut flow.normal, body.normal);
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
        let Some(facts) = flow.normal.as_mut() else {
            return;
        };
        for (index, slot) in &clause.operands {
            if !slot.conditional_binding {
                continue;
            }
            if let Some(name) = call.words.arguments().literal_at(*index)
                && tcl_syntax::naming::is_bare_var_name(name)
            {
                facts.write(name.to_owned(), Existence::Pending);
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
            && self.unbind_evidence != UnbindEvidence::TracePossible
            && lists.all(|list| {
                let text = call.words.arguments().literal_at(list).or_else(|| {
                    let WordExpr::Variable { spelling, .. } = args.get(list)? else {
                        return None;
                    };
                    let name = crate::naming::normalise_var_name(spelling);
                    facts.values.get(facts.place(name)).map(String::as_str)
                });
                text.is_some_and(|text| text.trim().is_empty())
            })
    }

    fn list_loop_runs(
        &self,
        call: &ResolvedInvocation<'_, '_>,
        plan: &tcl_registry::ClausePlan,
    ) -> Option<bool> {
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
        groups.try_fold(false, |runs, (names, values)| {
            let dict_header = self
                .registry
                .arg_type_hint(
                    call.canonical_command,
                    &[words.literal_at(0).unwrap_or_default()],
                    values,
                )
                .is_some_and(|hint| hint.expected == Some(tcl_registry::TclType::Dict));
            let values =
                tcl_syntax::list::split_list_in(words.literal_at(values)?, escapes).ok()?;
            if dict_header && !values.len().is_multiple_of(2) {
                return None;
            }
            let Some(names) = words.literal_at(names) else {
                // An empty value list adds no iterations even with computed names.
                return values.is_empty().then_some(runs);
            };
            let names = tcl_syntax::list::split_list_in(names, escapes).ok()?;
            if names.is_empty() || (dict_header && names.len() != 2) {
                return None;
            }
            Some(runs || !values.is_empty())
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
                facts.write(name.into_owned(), Existence::Bound(BindingKind::Either));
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
            if let Some(word) = index.and_then(|index| args.get(index)) {
                self.read(flow, name, absolute_span(word.source().span, base));
            }
        }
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
        if let Some((array, _)) = crate::naming::split_element_ref(facts.place(name))
            && self.at(facts, array) == Existence::Unbound
        {
            let array = array.to_owned();
            facts.whole.insert(array);
        }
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
                    facts.write(name, Existence::Bound(kind));
                }
            }
            return;
        }
        for name in names {
            let bound = Existence::Bound(BindingKind::Scalar);
            let fact = if must_write {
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
            facts.write(name, fact);
        }
    }

    fn effects(
        &mut self,
        call: &ResolvedInvocation<'_, '_>,
        args: &[WordExpr],
        writes: tcl_registry::VariableWriteProjection,
        initialises: bool,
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
        let dispatch_uncertain = facts.dispatch_uncertain;
        let transitions = call.state_transitions();
        let establishes_trace = transitions.facts().iter().any(|fact| {
            crate::command_binding::may_establish_alias_trace(&fact.transition, traits)
        });
        self.may_have_trace |= establishes_trace;
        if establishes_trace {
            self.unbind_evidence = UnbindEvidence::TracePossible;
        } else if self.unbind_evidence == UnbindEvidence::ExactCompletion
            && transitions.variable_aliases().next().is_some()
        {
            self.unbind_evidence = UnbindEvidence::TraceFree;
        }
        facts.dispatch_uncertain |=
            transitions.command_resolution_impact() != tcl_registry::CommandResolutionImpact::None;
        if writes.opaque_variable_frame {
            match computed_element_arrays(call, args) {
                Some(arrays) => {
                    for array in arrays {
                        facts.write(array.to_owned(), Existence::Pending);
                    }
                }
                None => facts.widen_places(),
            }
        }
        for alias in transitions
            .variable_aliases()
            .filter(|alias| !alias.writes_value)
        {
            if let Some(local) = alias.local.literal() {
                facts.write(local.to_owned(), Existence::Pending);
            } else {
                facts.widen_places();
            }
        }
        let assigned = (call.semantics.value.writes_value_word() && args.len() == 2)
            .then(|| call.words.arguments().literal_at(1))
            .flatten();
        let assigned = assigned.and_then(|value| {
            let [name] = writes.literal_names.as_slice() else {
                return None;
            };
            Some((facts.place(name).to_owned(), value.to_owned()))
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
            facts.unbound.insert(globalless(&name).to_owned());
        }
        if traits.contains(Traits::DESTROYS_VARIABLE) {
            let removed = if self.unbind_evidence == UnbindEvidence::TracePossible {
                Existence::Pending
            } else {
                Existence::Unbound
            };
            for name in self
                .registry
                .variable_read_projection(call.words)
                .literal_names
            {
                facts.unbind(&name, removed);
            }
        }
        self.finish_invocation(call, flow, dispatch_uncertain);
    }

    fn finish_invocation(
        &self,
        call: &ResolvedInvocation<'_, '_>,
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
        if let Some(code) = terminal {
            if dispatch_uncertain {
                let stopped = flow.normal.clone();
                self.join_completion(flow, None, stopped);
            } else {
                let stopped = flow.normal.take();
                self.join_completion(flow, code, stopped);
            }
        }
    }

    fn phases(
        &mut self,
        args: &[WordExpr],
        base: u32,
        phases: OrderedCallerScripts,
        flow: &mut Flow,
    ) {
        self.words(args, base, flow, 0);
        self.guard = phases
            .guard
            .and_then(|index| Some(absolute_span(args.get(index)?.source().span, base)));
        let mut scripts = Flow {
            normal: flow.normal.take(),
            ..Flow::default()
        };
        for index in [phases.setup, phases.body].into_iter().flatten() {
            self.script_word(&args[index], base, &mut scripts, 0);
        }
        self.observe_completion(&mut scripts);
        if let Some(index) = phases.cleanup {
            self.script_word(&args[index], base, &mut scripts, 0);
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
        let place = facts.place(&fact.place);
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
    subexpressions(expr)
        .into_iter()
        .filter_map(|node| match node {
            ExprNode::Command { start, text, .. } => Some((*start, text.as_str())),
            _ => None,
        })
        .collect()
}

/// `expr` and every expression in it.
fn subexpressions(expr: &ExprNode) -> Vec<&ExprNode> {
    let mut found = Vec::new();
    let mut pending = vec![expr];
    while let Some(node) = pending.pop() {
        found.push(node);
        match node {
            ExprNode::Unary { operand, .. } => pending.push(operand),
            ExprNode::Binary { left, right, .. } => pending.extend([&**left, &**right]),
            ExprNode::Ternary {
                condition,
                true_branch,
                false_branch,
            } => pending.extend([&**condition, &**true_branch, &**false_branch]),
            ExprNode::Call { args, .. } => pending.extend(args),
            _ => {}
        }
    }
    found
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

fn absolute_span(span: Span, base: u32) -> Span {
    Span::new(base + span.start(), base + span.end())
}

fn resolved_head(analyser: &Analyser, word: &WordExpr, base: u32) -> Option<String> {
    let value = effective_invocation_word(word, &analyser.lexer_config(), analyser.word_rules());
    let head = value.as_registry_word().literal()?;
    let HeadVerdict::Builtin(target) = analyser
        .head_identities
        .verdict_at(head, base + word.source().span.start())
    else {
        return None;
    };
    Some(target)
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
    use tcl_registry::hooks::LoweringHookId;

    let lookup = resolved_head(analyser, head, base)?;
    if is_declared_head(declared_heads, execution_namespace, &lookup) {
        return None;
    }
    let spec = registry.get(&lookup)?;
    let eager_scripts = args.iter().any(WordExpr::may_substitute_command);
    if let Some(select) = spec.ordered_caller_scripts {
        // A selected host may install a trace even when we decline to replay it.
        *host_count += 1;
        // A lexical verdict cannot account for command table effects
        // during the host's own substitutions.
        if eager_scripts {
            return None;
        }
        let values = arguments(args);
        return select(InvocationArguments::structured(&values)).map(Projection::Phases);
    }
    if matches!(statement, Statement::Barrier { .. })
        && spec.lowering_hook == Some(LoweringHookId::While)
    {
        return Some(Projection::Invocation);
    }
    if !eager_scripts || !matches!(statement, Statement::Call { .. }) {
        return None;
    }
    let embedded = crate::ir_helpers::evaluated_command_substitutions(statement, registry);
    if embedded.opaque {
        return None;
    }
    let mut needs_ordered_reads = false;
    for words in embedded.all_commands() {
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
    needs_ordered_reads.then_some(Projection::Invocation)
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
    args: &'a [WordExpr],
    projection: Projection<'a>,
    prelude: std::ops::Range<usize>,
}

impl ProjectionCall<'_> {
    fn entry_existence(
        &self,
        analyser: &Analyser,
        fu: &FunctionUnit,
        frame: &ReadFrame<'_>,
        registry: &CommandRegistry,
        name: &str,
        replayed: &FxHashMap<(BlockId, usize), (Facts, bool)>,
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
        } else if point != self.index {
            OrderedEntry::BeforePrelude
        } else {
            OrderedEntry::Invocation
        };
        let earlier = |at: usize, name: &str| {
            replayed
                .get(&(self.block, at))
                .map_or(EarlierScript::Unknown, |(facts, guarded)| {
                    facts.leave(name, *guarded)
                })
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
            Projection::Phases(_) | Projection::Invocation => self
                .args
                .iter()
                .map(|word| word.source().span.as_range().len())
                .sum(),
        };
        source.saturating_mul(MAX_BRACKET_TEXT_DEPTH.0 as usize)
    }

    fn replay(&self, reads: &mut Reads<'_>, base: u32) -> Option<Flow> {
        let mut flow = Flow::continuing(Facts {
            root: reads.root,
            ..Facts::default()
        });
        match self.projection {
            Projection::Phases(phases) => reads.phases(self.args, base, phases, &mut flow),
            Projection::Invocation => {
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

fn projection_calls<'a>(
    analyser: &Analyser,
    registry: &CommandRegistry,
    declared_heads: &FxHashSet<String>,
    fu: &'a FunctionUnit,
    frame: &ReadFrame<'_>,
    base: u32,
) -> (Vec<ProjectionCall<'a>>, usize) {
    let mut calls = Vec::new();
    let mut host_count = 0;
    for &block in frame.considered {
        let Some(cfg_block) = fu.cfg.blocks.get(&block) else {
            continue;
        };
        for (entry_index, statement) in cfg_block.statements.iter().enumerate() {
            if let Some(call) = effects_call(fu, block, entry_index, base)
                && frame.scope_aliases.is_empty()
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
            let Some(projection) = projection(
                analyser,
                registry,
                (declared_heads, frame.execution_namespace),
                statement,
                (head, args),
                base,
                &mut host_count,
            ) else {
                continue;
            };
            if matches!(projection, Projection::Invocation) && !frame.scope_aliases.is_empty() {
                // A spelling may refer to another cell. The existing verdict
                // has the link's identity; this projection tracks spellings.
                continue;
            }
            let Ok(index) = i32::try_from(entry_index) else {
                continue;
            };
            // Synthetic word effects describe what the whole host may do.
            // Its first argument still sees the state from before those effects.
            let prelude = if matches!(projection, Projection::Invocation) {
                cfg_block.statements[..entry_index]
                    .iter()
                    .rev()
                    .take_while(|stmt| {
                        stmt.synthetic_marker().is_some() && stmt.span() == statement.span()
                    })
                    .count()
            } else {
                0
            };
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
    use crate::cfg::Terminator;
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
            let bare = matches!(
                next,
                Statement::ExprEval { .. }
                    | Statement::AssignExpr { .. }
                    | Statement::AssignValue { .. }
                    | Statement::Incr { .. }
            );
            if !bare || next.span() != point.span() {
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
        args: &[],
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
}

impl Replays {
    /// Whether a script on every path to `at` of the root frame bound `name`,
    /// which no statement there binds or unsets and no other script may unset.
    /// The host may skip a script, so this is a possible binding, not a proof.
    pub fn may_have_bound(
        &self,
        fu: &FunctionUnit,
        (block, index): (BlockId, i32),
        (name, version): (&str, Version),
    ) -> bool {
        if !fu.cfg.root_frame
            || self.completed.is_empty()
            || fu
                .ssa
                .var_symbol(name)
                .is_some_and(|symbol| fu.ssa.binding_version(symbol, version) != 0)
            || twin(name).is_some_and(|twin| version_before(fu, (block, index), &twin) != 0)
        {
            return false;
        }
        let ends = |leaves: EarlierScript| {
            self.completed
                .iter()
                .filter(move |(_, facts)| {
                    facts.leave(name, false) == leaves
                        && (leaves != EarlierScript::Binds || facts.wrote(name))
                })
                .map(|(at, _)| *at)
        };
        ends(EarlierScript::Unbinds).next().is_none()
            && ends(EarlierScript::Binds).any(|(from, at)| {
                if from == block {
                    index < 0 || at < index
                } else {
                    !reaches_without(fu, block, from)
                }
            })
    }
}

/// The version of `name` that reaches statement `index` of `block`.
fn version_before(fu: &FunctionUnit, (block, index): (BlockId, i32), name: &str) -> Version {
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
    calls.sort_unstable_by_key(|call| (order.get(&call.block), call.block, call.index));
}

pub(super) fn collect(
    analyser: &Analyser,
    fu: &FunctionUnit,
    frame: &ReadFrame<'_>,
    first: &mut std::collections::HashMap<String, Span>,
) -> Replays {
    let mut projected = Replays::default();
    let Some(registry) = analyser.registry.as_deref() else {
        return projected;
    };
    if fu.tier != AnalysisTier::Deep || frame.unseen.may_write_by_name() {
        return projected;
    }
    let Ok(base) = u32::try_from(fu.base_offset) else {
        return projected;
    };
    let declared_heads = declared_heads(analyser, registry);
    let (mut calls, host_count) =
        projection_calls(analyser, registry, &declared_heads, fu, frame, base);
    sort_in_execution_order(fu, &mut calls);
    // Other selected scripts may have installed a trace beyond this replay.
    let trace_possible = !frame.initial_global
        || frame.trace_evidence != TraceEvidence::TopLevelTraceFree
        || host_count != 1;
    let map = analyser.cached_source_map();
    let guards = Guards::new(analyser, registry, frame);
    let mut previous = None;
    let mut replayed = FxHashMap::default();
    for call in calls {
        let ProjectionCall {
            block,
            index,
            projection,
            ..
        } = call;
        let selected_script = matches!(projection, Projection::Phases(_));
        let inherited = previous
            .as_ref()
            .filter(|_| selected_script)
            .map_or_else(FxHashSet::default, |prior| {
                prior_script_writes(analyser, fu, registry, (block, index), prior)
            });
        let entry = |name: &str| {
            let fact = call.entry_existence(analyser, fu, frame, registry, name, &replayed);
            if matches!(fact, Existence::Unbound | Existence::MayBound)
                && (inherited.contains(name)
                    || (selected_script
                        && projected.may_have_bound(
                            fu,
                            (block, index),
                            (name, version_before(fu, (block, index), name)),
                        )))
            {
                Existence::Pending
            } else {
                fact
            }
        };
        let mut ordered = std::collections::HashMap::new();
        let (may_have_trace, unbind_evidence) =
            call.trace_evidence(trace_possible, frame.trace_evidence, host_count);
        let mut reads = Reads {
            analyser,
            registry,
            declared_heads: &declared_heads,
            execution_namespace: frame.execution_namespace,
            command_mutations: frame.command_mutations,
            map: &map,
            entry: &entry,
            first: &mut ordered,
            complete: true,
            may_have_trace,
            unbind_evidence,
            work_left: call.work(),
            guards: &guards,
            guard: None,
            root: fu.cfg.root_frame,
            caught: None,
        };
        if let Some(flow) = call.replay(&mut reads, base) {
            keep_first(first, ordered);
            projected.projected.insert((block, index));
            if let Projection::Phases(phases) = projection {
                if let (Some(facts), None) = (&flow.normal, phases.guard) {
                    projected.completed.push(((block, index), facts.clone()));
                }
                if let (Some(facts), Ok(at)) = (&flow.normal, usize::try_from(index)) {
                    replayed.insert((block, at), (facts.clone(), phases.guard.is_some()));
                }
                previous = flow
                    .normal
                    .filter(|facts| !facts.opaque && !facts.dispatch_uncertain)
                    .map(|facts| {
                        (
                            block,
                            index,
                            completed_script_writes(inherited, facts, phases),
                        )
                    });
            }
        } else if selected_script {
            previous = None;
        }
    }
    projected
}

/// `name` without the marker of the global namespace, where test scripts run.
/// The other spelling of a global a root script names.
fn twin(name: &str) -> Option<String> {
    let bare = globalless(name);
    (!tcl_syntax::naming::is_qualified(bare.as_bytes())).then(|| {
        if bare.len() == name.len() {
            format!("::{bare}")
        } else {
            bare.to_owned()
        }
    })
}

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
    (prior_block, prior_index, names): &(BlockId, i32, FxHashSet<String>),
) -> FxHashSet<String> {
    if block != *prior_block {
        return FxHashSet::default();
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
        .filter(|name| {
            let base =
                crate::naming::split_element_ref(name).map_or(name.as_str(), |(base, _)| base);
            between.iter().all(|statement| {
                !statement.defs.keys().any(|&symbol| {
                    let written = fu.ssa.var_name(symbol);
                    let written = if fu.cfg.root_frame {
                        crate::naming::root_variable_spelling(written)
                    } else {
                        written
                    };
                    written == *name || written == base
                }) && !crate::sccp::may_clobber_existence(
                    &statement.statement,
                    (&fu.ssa, &fu.cfg),
                    registry,
                    analyser.lexer_config(),
                    (name, Existence::Bound(BindingKind::Either)),
                )
            })
        })
        .cloned()
        .collect()
}

fn completed_script_writes(
    mut earlier: FxHashSet<String>,
    facts: Facts,
    phases: OrderedCallerScripts,
) -> FxHashSet<String> {
    earlier.retain(|name| {
        // `incr n` leaves an unproven place unproven.
        let kept = facts.places.get(name) == Some(&Existence::Pending)
            && !facts.unbound.contains(globalless(name));
        (kept || !facts.written.contains(name))
            && crate::naming::split_element_ref(name)
                .is_none_or(|(array, _)| !facts.written.contains(array))
    });
    if phases.guard.is_none() {
        earlier.extend(
            facts
                .written
                .into_iter()
                .filter(|name| matches!(facts.places.get(name), Some(Existence::Bound(_)))),
        );
    }
    earlier
}

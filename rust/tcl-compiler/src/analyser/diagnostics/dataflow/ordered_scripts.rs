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

//! Source-mapped W210 reads in a registry-selected caller-frame script sequence.

use rustc_hash::{FxHashMap, FxHashSet};
use tcl_lexer::{SourceMap, Span, word_parts};
use tcl_registry::spec::OrderedCallerScripts;
use tcl_registry::value_transfer::{AnalysisTier, BindingKind, Existence};
use tcl_registry::{
    ArgRole, ClauseTiming, CommandRegistry, InvocationArguments, InvocationWord, InvocationWords,
    ResolvedInvocation, Traits,
};

use super::read_verdict::ReadFrame;
use crate::analyser::state::Analyser;
use crate::cfg::BlockId;
use crate::compilation_unit::FunctionUnit;
use crate::depth_guard::MAX_BRACKET_TEXT_DEPTH;
use crate::ir::{CommandTokens, Statement, WordExpr, WordPart};
use crate::realm::HeadVerdict;
use crate::registry_invocation::effective_invocation_word;
use crate::segmenter::segment_commands_with_offset_and_config;

type Facts = FxHashMap<String, Existence>;

#[derive(Default)]
struct Flow {
    normal: Option<Facts>,
    stopped: Option<Facts>,
}

impl Flow {
    fn continuing(facts: Facts) -> Self {
        Self {
            normal: Some(facts),
            stopped: None,
        }
    }
}

struct Reads<'a> {
    analyser: &'a Analyser,
    registry: &'a CommandRegistry,
    entry: &'a dyn Fn(&str) -> Existence,
    first: &'a mut std::collections::HashMap<String, Span>,
}

impl Reads<'_> {
    fn at(&self, facts: &Facts, name: &str) -> Existence {
        facts
            .get(name)
            .copied()
            .unwrap_or_else(|| (self.entry)(name))
    }

    fn join(&self, slot: &mut Option<Facts>, incoming: Option<Facts>) {
        let Some(incoming) = incoming else { return };
        let Some(current) = slot else {
            *slot = Some(incoming);
            return;
        };
        let original = current.clone();
        for (name, value) in current.iter_mut() {
            *value = value.join(self.at(&incoming, name));
        }
        for (name, value) in incoming {
            let joined = self.at(&original, &name).join(value);
            current.entry(name).or_insert(joined);
        }
    }

    fn read(&mut self, flow: &mut Flow, name: &str, span: Span) {
        let Some(facts) = flow.normal.as_ref() else {
            return;
        };
        let fact = self.at(facts, name);
        if matches!(fact, Existence::Unbound | Existence::MayBound) {
            self.first
                .entry(name.to_owned())
                .and_modify(|first| {
                    if span.start() < first.start() {
                        *first = span;
                    }
                })
                .or_insert(span);
            self.join(&mut flow.stopped, flow.normal.clone());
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
        self.read(flow, name, Span::new(base, base + len));
    }

    fn substitute_text(&mut self, text: &str, base: u32, flow: &mut Flow, depth: u32) {
        use word_parts::{SubstFlags, WordPart as Part};
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            return;
        }
        let config = self.analyser.lexer_config();
        for component in
            word_parts::decompose_spanned(text.as_bytes(), SubstFlags::compiled_word(), config)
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
        if let WordExpr::BracedLiteral { text, source } = word {
            self.script(text, base + source.span.start() + 1, flow, depth + 1);
        }
    }

    fn script(&mut self, text: &str, base: u32, flow: &mut Flow, depth: u32) {
        if flow.normal.is_none() || MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            return;
        }
        let config = self.analyser.lexer_config();
        let map = SourceMap::new(&self.analyser.source);
        for seg in segment_commands_with_offset_and_config(text, base, config) {
            let tokens = CommandTokens::from_segmented(&map, config, &seg);
            self.command(&tokens.word_exprs, flow, depth);
            if flow.normal.is_none() {
                break;
            }
        }
    }

    fn command(&mut self, words: &[WordExpr], flow: &mut Flow, depth: u32) {
        self.words(words, 0, flow, depth);
        let Some((head, args)) = words.split_first() else {
            return;
        };
        let Some(lookup) = resolved_head(self.analyser, head, 0) else {
            self.join(&mut flow.stopped, flow.normal.clone());
            return;
        };
        let values = arguments(args);
        let invocation_words =
            InvocationWords::structured(InvocationWord::Literal(&lookup), &values);
        let resolution = self
            .registry
            .resolve_structured_invocation(invocation_words, self.registry.own_surface_query());
        let Some(call) = resolution.resolved() else {
            self.join(&mut flow.stopped, flow.normal.clone());
            return;
        };
        self.clauses(&call, args, flow, depth);
        self.effects(&call, args, flow);
    }

    fn clauses(
        &mut self,
        call: &ResolvedInvocation<'_, '_>,
        args: &[WordExpr],
        flow: &mut Flow,
        depth: u32,
    ) {
        let Some(plan) = call.clause_plan().filter(|plan| plan.defect.is_none()) else {
            return;
        };
        let mut alternative = None;
        for clause in &plan.clauses {
            let expression = clause
                .operand(ArgRole::Expr)
                .and_then(|index| args.get(index));
            let condition = if let Some(WordExpr::BracedLiteral { text, source }) = expression {
                self.substitute_text(text, source.span.start() + 1, flow, depth);
                tcl_syntax::boolean::truthiness_in_every_release(text)
            } else {
                None
            };
            let Some(word) = clause
                .operand(ArgRole::Body)
                .and_then(|index| args.get(index))
            else {
                continue;
            };
            if condition == Some(false) {
                continue;
            }
            let Some(entry) = flow.normal.clone() else {
                break;
            };
            let mut body = Flow::continuing(entry);
            if clause.timing == ClauseTiming::PerIteration {
                self.bind_loop_names(call, &mut body);
            }
            self.script_word(word, 0, &mut body, depth);
            match clause.timing {
                ClauseTiming::Protected => {
                    self.join(&mut body.normal, body.stopped);
                    flow.normal = body.normal;
                }
                ClauseTiming::Selected => {
                    self.join(&mut alternative, body.normal);
                    self.join(&mut flow.stopped, body.stopped);
                    if condition == Some(true) || clause.is_default {
                        flow.normal = None;
                        break;
                    }
                }
                ClauseTiming::PerIteration
                | ClauseTiming::LoopFixture(tcl_registry::LoopPhase::Next) => {
                    self.join(&mut flow.normal, body.normal);
                    self.join(&mut flow.stopped, body.stopped);
                }
                _ => {
                    flow.normal = body.normal;
                    self.join(&mut flow.stopped, body.stopped);
                }
            }
        }
        self.join(&mut flow.normal, alternative);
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
        let Some(facts) = flow.normal.as_mut() else {
            return;
        };
        for index in indices {
            if let Some(names) = words.literal_at(index)
                && let Ok(names) =
                    tcl_syntax::list::split_list_in(names, self.analyser.lexer_config().escapes)
            {
                for name in names {
                    facts.insert(name.into_owned(), Existence::Bound(BindingKind::Either));
                }
            }
        }
    }

    fn effects(&mut self, call: &ResolvedInvocation<'_, '_>, args: &[WordExpr], flow: &mut Flow) {
        let writes = self.registry.variable_write_projection(call.words);
        let reads = self.registry.variable_read_projection(call.words);
        let traits = call.semantics.traits;
        for name in &reads.literal_names {
            let span = (0..args.len())
                .find(|&index| call.words.arguments().literal_at(index) == Some(name))
                .map(|index| args[index].source().span);
            if let Some(span) = span
                && !traits.contains(Traits::DESTROYS_VARIABLE)
            {
                self.read(flow, name, span);
            }
        }
        let Some(facts) = flow.normal.as_mut() else {
            return;
        };
        for name in writes.literal_names {
            facts.insert(name, Existence::Bound(BindingKind::Either));
        }
        if traits.contains(Traits::DESTROYS_VARIABLE) {
            for name in reads.literal_names {
                facts.insert(name, Existence::Unbound);
            }
        }
        if traits.contains(Traits::TERMINATES_BLOCK) {
            let stopped = flow.normal.take();
            self.join(&mut flow.stopped, stopped);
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
        let mut scripts = Flow {
            normal: flow.normal.take(),
            stopped: None,
        };
        for index in [phases.setup, phases.body].into_iter().flatten() {
            self.script_word(&args[index], base, &mut scripts, 0);
        }
        self.join(&mut scripts.normal, scripts.stopped.take());
        if let Some(index) = phases.cleanup {
            self.script_word(&args[index], base, &mut scripts, 0);
        }
    }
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

fn arguments(words: &[WordExpr]) -> Vec<InvocationWord<'_>> {
    words
        .iter()
        .map(crate::registry_invocation::invocation_word)
        .collect()
}

pub(super) fn collect(
    analyser: &Analyser,
    fu: &FunctionUnit,
    frame: &ReadFrame<'_>,
    first: &mut std::collections::HashMap<String, Span>,
) -> FxHashSet<(BlockId, i32)> {
    let mut projected = FxHashSet::default();
    let Some(registry) = analyser.registry.as_deref() else {
        return projected;
    };
    if fu.tier != AnalysisTier::Deep || frame.unseen.may_write_by_name() {
        return projected;
    }
    let Ok(base) = u32::try_from(fu.base_offset) else {
        return projected;
    };
    for &block in frame.considered {
        let Some(cfg_block) = fu.cfg.blocks.get(&block) else {
            continue;
        };
        for (index, statement) in cfg_block.statements.iter().enumerate() {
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
            let Some(lookup) = resolved_head(analyser, head, base) else {
                continue;
            };
            let Some(select) = registry
                .get(&lookup)
                .and_then(|spec| spec.ordered_caller_scripts)
            else {
                continue;
            };
            let values = arguments(args);
            let Some(phases) = select(InvocationArguments::structured(&values)) else {
                continue;
            };
            let Ok(index) = i32::try_from(index) else {
                continue;
            };
            let entry = |name: &str| analyser.script_entry_existence(fu, frame, block, index, name);
            let mut reads = Reads {
                analyser,
                registry,
                entry: &entry,
                first,
            };
            reads.phases(args, base, phases, &mut Flow::continuing(Facts::default()));
            projected.insert((block, index));
        }
    }
    projected
}

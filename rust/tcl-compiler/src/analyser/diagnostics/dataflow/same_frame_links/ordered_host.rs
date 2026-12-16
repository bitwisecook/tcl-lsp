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

//! Complete W210 read coverage for a plain host's eager substitutions.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use tcl_lexer::{LexerConfig, Span};
use tcl_registry::value_transfer::{BindingKind, EvalRoute, Existence, NativeEvalId};
use tcl_registry::{
    CommandRegistry, IntrinsicId, InvocationWord, InvocationWords, SemanticOperationId, Traits,
};

use super::{Cells, local_name};
use crate::command_binding::ModuleCommandMutations;
use crate::compilation_unit::FunctionUnit;
use crate::ir::{CommandTokens, WordExpr};
use crate::ir_helpers::{
    SourceSubstitutionCoverage, SourceSubstitutionEvent, observe_written_substitution,
};

pub(super) enum HostProof {
    /// No recovery ran. Use the existing prefix walk.
    Unexamined,
    /// Recovery found no nested command. The direct host may still advance.
    NoCommands,
    /// The prefix stops at this host. Only these reads are proven bound.
    Nested(HashSet<String>),
}

/// The caller has proved a trusted scalar-link prefix and the absence of
/// traces and changes to command resolution. This replay never changes it.
pub(super) fn prove(
    cells: &Cells<'_>,
    tokens: &CommandTokens,
    unit: &FunctionUnit,
    source: &str,
    registry: &CommandRegistry,
    mutations: &ModuleCommandMutations,
) -> HostProof {
    let Some((host, command, span)) = host_words(tokens, unit, source, registry) else {
        return HostProof::Unexamined;
    };
    let mut replay = Replay {
        cells: (*cells).clone(),
        reads: HashMap::new(),
        source,
        bracket: span,
        registry,
        mutations,
        complete: true,
        events_left: 128,
    };
    let Some(host_operation) = invocation(&host, true, registry, mutations) else {
        return HostProof::Unexamined;
    };

    for word in &host {
        match *word {
            SourceWord::Literal(_) => {}
            SourceWord::Read(name) => replay.read(name),
            SourceWord::Substitution(..) => {
                let replay = RefCell::new(&mut replay);
                let observe =
                    |event: SourceSubstitutionEvent<'_>| replay.borrow_mut().observe(event);
                match observe_written_substitution(command, span.start(), registry, &observe) {
                    SourceSubstitutionCoverage::Empty => return HostProof::NoCommands,
                    SourceSubstitutionCoverage::Incomplete => {
                        return HostProof::Nested(HashSet::new());
                    }
                    SourceSubstitutionCoverage::Observed => {}
                }
            }
        }
    }
    // The host's own by-name operands, if admitted, execute after its eager
    // words. A later host dispatch cannot cancel an earlier source read.
    if !replay.complete || replay.apply_operation(host_operation).is_none() {
        return HostProof::Nested(HashSet::new());
    }
    HostProof::Nested(
        replay
            .reads
            .into_iter()
            .filter_map(|(name, bound)| bound.then_some(name))
            .collect(),
    )
}

fn host_words<'s>(
    tokens: &CommandTokens,
    unit: &FunctionUnit,
    source: &'s str,
    registry: &CommandRegistry,
) -> Option<(Vec<SourceWord<'s>>, &'s str, Span)> {
    if !is_source_invocation(tokens) || tokens.words().len() > 16 {
        return None;
    }
    // Check clear ineligibility without reading the whole source word again.
    let mut substitutions = tokens
        .words()
        .iter()
        .enumerate()
        .filter_map(|(index, word)| word.command_substitution_site().map(|span| (index, span)));
    let (index, span) = substitutions.next()?;
    if index == 0
        || span.end().checked_sub(span.start())? > 16 * 1024
        || substitutions.next().is_some()
    {
        return None;
    }
    let config = LexerConfig::for_profile(registry.profile());
    let words: Vec<_> = tokens
        .words()
        .iter()
        .map(|word| source_word(source, word, config, |span| unit.abs_span(span)))
        .collect::<Option<_>>()?;
    let SourceWord::Substitution(command, span) = words[index] else {
        return None;
    };
    Some((words, command, span))
}

fn is_source_invocation(tokens: &CommandTokens) -> bool {
    tokens.synthetic.is_none()
        && tokens.words_align_with_argv_text()
        && !tokens.has_argument_expansion()
}

#[derive(Clone, Copy)]
enum SourceWord<'s> {
    Literal(&'s str),
    Read(&'s str),
    Substitution(&'s str, Span),
}

impl SourceWord<'_> {
    fn invocation_word(&self) -> InvocationWord<'_> {
        match *self {
            Self::Literal(text) => InvocationWord::Literal(text),
            Self::Read(_) | Self::Substitution(..) => InvocationWord::Dynamic,
        }
    }
}

fn source_word<'s>(
    source: &'s str,
    word: &WordExpr,
    config: LexerConfig,
    relocate: impl FnOnce(Span) -> Span,
) -> Option<SourceWord<'s>> {
    let span = relocate(word.source_span()?);
    // Check the raw region before using the lexer range owner. WordExpr uses
    // the same inner-end convention for complete braced words and brackets.
    source.get(span.as_range())?;
    let full = tcl_lexer::word_span_at(source, span);
    let raw = source.get(full.as_range())?;
    match word {
        WordExpr::Literal { text, .. } if raw == text.as_str() => Some(SourceWord::Literal(raw)),
        WordExpr::BracedLiteral { text, .. } if !text.contains('\\') => {
            let inner = raw.strip_prefix('{')?.strip_suffix('}')?;
            (inner == text.as_str()).then_some(SourceWord::Literal(inner))
        }
        WordExpr::Variable { .. } => {
            let reference = tcl_lexer::whole_var_ref(raw, config)?;
            let name = reference.name_in(raw);
            (reference.index.is_none() && local_name(name)).then_some(SourceWord::Read(name))
        }
        WordExpr::CommandSubstitution { spelling, .. } if raw == spelling.as_str() => {
            raw.strip_prefix('[')?.strip_suffix(']')?;
            Some(SourceWord::Substitution(raw, full))
        }
        _ => None,
    }
}

struct Replay<'a, 'cells> {
    cells: Cells<'cells>,
    reads: HashMap<String, bool>,
    source: &'a str,
    bracket: Span,
    registry: &'a CommandRegistry,
    mutations: &'a ModuleCommandMutations,
    complete: bool,
    events_left: usize,
}

impl Replay<'_, '_> {
    fn read(&mut self, name: &str) {
        if self.cells.observed.contains(name) {
            let bound = self.cells.target(name).is_some_and(local_name)
                && self.cells.existence(name) == Existence::Bound(BindingKind::Scalar);
            self.reads
                .entry(name.to_owned())
                .and_modify(|all_bound| *all_bound &= bound)
                .or_insert(bound);
        }
    }

    fn observe(&mut self, event: SourceSubstitutionEvent<'_>) {
        if !self.complete {
            return;
        }
        let Some(left) = self.events_left.checked_sub(1) else {
            self.complete = false;
            return;
        };
        self.events_left = left;
        self.complete = self.apply(event).is_some();
    }

    fn apply(&mut self, event: SourceSubstitutionEvent<'_>) -> Option<()> {
        let config = LexerConfig::for_profile(self.registry.profile());
        match event {
            SourceSubstitutionEvent::Incomplete => None,
            SourceSubstitutionEvent::Script(span) => self.contains(span).then_some(()),
            SourceSubstitutionEvent::Word { word, script, base } => {
                self.script_matches(script, base)?;
                if let SourceWord::Read(name) = source_word(script, word, config, |span| span)? {
                    self.read(name);
                }
                Some(())
            }
            SourceSubstitutionEvent::Dispatch {
                tokens,
                script,
                base,
            } => {
                self.script_matches(script, base)?;
                if !is_source_invocation(tokens) {
                    return None;
                }
                let words: Vec<_> = tokens
                    .words()
                    .iter()
                    .map(|word| source_word(script, word, config, |span| span))
                    .collect::<Option<_>>()?;
                let operation = invocation(&words, false, self.registry, self.mutations)?;
                self.apply_operation(operation)
            }
        }
    }

    fn contains(&self, span: Span) -> bool {
        self.bracket.start() <= span.start() && span.end() <= self.bracket.end()
    }

    fn script_matches(&self, script: &str, base: u32) -> Option<()> {
        let span = Span::new(base, base.checked_add(u32::try_from(script.len()).ok()?)?);
        (self.contains(span) && self.source.get(span.as_range()) == Some(script)).then_some(())
    }

    fn apply_operation(&mut self, operation: Operation<'_>) -> Option<()> {
        match operation {
            Operation::Container => Some(()),
            Operation::Read(name) => {
                self.read(name);
                Some(())
            }
            Operation::Write(name) => {
                if !self.cells.target(name).is_some_and(local_name) {
                    return None;
                }
                // A later eager read proves this ordinary setter returned
                // normally. There is no catch, short-circuit, or callback
                // in an admitted path by which it could bypass the store.
                self.cells
                    .write(name, Existence::Bound(BindingKind::Scalar))
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Operation<'a> {
    Container,
    Read(&'a str),
    Write(&'a str),
}

fn invocation<'s>(
    words: &[SourceWord<'s>],
    host: bool,
    registry: &CommandRegistry,
    mutations: &ModuleCommandMutations,
) -> Option<Operation<'s>> {
    let (SourceWord::Literal(head), args) = words.split_first()? else {
        return None;
    };
    if !mutations.trusts(head) {
        return None;
    }
    let invocation_args: Vec<_> = args.iter().map(SourceWord::invocation_word).collect();
    let words = InvocationWords::structured(InvocationWord::Literal(head), &invocation_args);
    let resolution = registry.resolve_structured_invocation(words, registry.own_surface_query());
    let call = resolution.resolved()?;
    let semantics = &call.semantics;
    if !semantics.traits.contains(Traits::FRAMELESS_RUNTIME)
        || semantics.frame_effect.is_some()
        || semantics.clause_grammar.is_some()
        || !semantics.arity.accepts(u16::try_from(args.len()).ok()?)
    {
        return None;
    }
    let reads = registry.variable_read_projection(words);
    let writes = registry.variable_write_projection(words);
    if reads.opaque_variable_frame
        || writes.opaque_variable_frame
        || !writes.read_before_write_names.is_empty()
        || !writes.unnamed_read_before_write_indices.is_empty()
    {
        return None;
    }
    let reads_none = reads.literal_names.is_empty();
    let writes_none = writes.literal_names.is_empty();
    let transparent_list = semantics.value.route()
        == Some(EvalRoute::Direct {
            id: NativeEvalId::ListOfArgs,
        });
    // Output happens after the only value operand. Only the outer host may
    // dispatch an output operation, since it can call into a channel.
    let output_host = host
        && args.len() == 1
        && semantics.operation == SemanticOperationId::Intrinsic(IntrinsicId::ChannelWrite);
    if reads_none && writes_none && (transparent_list || output_host) {
        return Some(Operation::Container);
    }
    if !semantics.value.writes_value_word() {
        return None;
    }
    match args {
        [SourceWord::Literal(name)]
            if local_name(name) && writes_none && only_name(&reads.literal_names, name) =>
        {
            Some(Operation::Read(name))
        }
        [SourceWord::Literal(name), _]
            if local_name(name) && reads_none && only_name(&writes.literal_names, name) =>
        {
            Some(Operation::Write(name))
        }
        _ => None,
    }
}

fn only_name(names: &[String], name: &str) -> bool {
    matches!(names, [literal] if literal.as_str() == name)
}

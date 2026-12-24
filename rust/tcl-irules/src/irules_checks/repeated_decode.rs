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
//! IRULE4006: a per-request handler that decodes one value twice.

use std::collections::HashMap;

use super::{IrulesCheckPayload, IrulesCheckWarning, IrulesSourceQuery, is_irules};
use tcl_analysis::value_shapes::command_substitution_tokens;
use tcl_binding::command_binding::cfg::BlockId;
use tcl_binding::command_binding::ir_facts::IrulesEventBodyBinding as _;
use tcl_binding::place_bridge::{PointResolveContexts, build_point_resolve_contexts_with_entry};
use tcl_binding::registry_invocation::{
    InvocationMetadataContext, hosted_source_taint_invocation,
    normal_transfer_invocation_with_metadata_context,
    resolved_tokens_invocation_with_metadata_context,
};
use tcl_binding::variable_bindings::FunctionSourceTokens;
use tcl_core_types::{DiagCode, Knowledge};
use tcl_dialect::model::SurfaceQuery;
use tcl_lexer::{LexerConfig, Span};
use tcl_lowering::ssa::{SsaSourceView, SsaStatement, Symbol, ValueKey};
use tcl_names::place::PlaceKind;
use tcl_registry::events::EventRegistry;
use tcl_registry::facts::FactView;
use tcl_registry::{InvocationWord, InvocationWords, ResultStability, Traits};
use tcl_source::words::WordExpr;
use tcl_unit::api::{CompilationUnit, FunctionUnit};

/// Copies followed from a decoded variable to the value's own assignment.
const MAX_COPIES: usize = 16;

type Site = (BlockId, usize);

/// `set output [decoder $input]`.
struct Decode {
    command: String,
    span: Span,
    output: Symbol,
    input: ValueKey,
}

struct Handler<'a> {
    function: &'a FunctionUnit,
    registry: FactView<'a>,
    metadata: Option<InvocationMetadataContext<'a>>,
    config: LexerConfig,
    definitions: HashMap<ValueKey, Site>,
    /// Name resolution at each statement, from the event's entry.
    points: PointResolveContexts,
}

impl Handler<'_> {
    /// The word a proven, unobserved scalar assignment stores, and its target.
    fn stored(&self, (block, index): Site) -> Option<(Symbol, WordExpr)> {
        let statement = self.statement((block, index))?;
        let (&target, _) = statement.defs.iter().next()?;
        if statement.defs.len() != 1 || !statement.may_defs.is_empty() {
            return None;
        }
        let tokens = self.function.cfg.source_tokens_at(block, index)?;
        let state = self.points.before_statement(block, index);
        if let Some(native) =
            normal_transfer_invocation_with_metadata_context(self.registry, self.metadata, tokens)
        {
            let word = native.stored_value_word(state, self.registry)?;
            return Some((target, word.clone()));
        }
        // A hosted event body authorises no native transfer. Its conditional
        // store selects the target cell instead.
        let store = self
            .points
            .conditional_logical_scalar_store_at(block, index, self.registry)?;
        let place = store.definition_place(self.registry)?;
        let [_, _, word] = tokens.words() else {
            return None;
        };
        if place.observed || place.dynamic || place.kind != PlaceKind::Scalar {
            return None;
        }
        Some((target, word.clone()))
    }

    fn statement(&self, (block, index): Site) -> Option<&SsaStatement> {
        self.function.ssa.blocks.get(&block)?.statements.get(index)
    }

    fn read(&self, (block, index): Site, word: &WordExpr) -> Option<ValueKey> {
        let read = SsaSourceView::at_statement(&self.function.ssa, block, index).read_word(word)?;
        Some((read.symbol, read.version.filter(|&version| version != 0)?))
    }

    fn decode(&self, site: Site) -> Option<Decode> {
        let (output, word) = self.stored(site)?;
        let parent = self.function.cfg.source_tokens_at(site.0, site.1);
        let commands = command_substitution_tokens(&word, parent, self.config)?;
        let [tokens] = commands.as_slice() else {
            return None;
        };
        let [head, argument] = tokens.words() else {
            return None;
        };
        let command =
            resolved_tokens_invocation_with_metadata_context(self.registry, self.metadata, tokens)
                .map(|call| call.facts.canonical_command)
                .or_else(|| {
                    let hosted = hosted_source_taint_invocation(self.registry, tokens)?;
                    Some(hosted.metadata.shape().command().to_owned())
                })?;
        let resolution = self.registry.resolve_structured_invocation(
            InvocationWords::structured(
                InvocationWord::Literal(&command),
                &[InvocationWord::Dynamic],
            ),
            None,
        );
        let facts = resolution.resolved()?.facts();
        // Stated facts are enough for advice; a rewrite would need them complete.
        if !facts
            .traits
            .contains(Traits::IS_UNESCAPE.union(Traits::CSE_CANDIDATE))
            || facts.result_stability != ResultStability::ReferentiallyTransparent
            || !facts.effects.legacy().side_effects.is_empty()
        {
            return None;
        }
        argument.sole_variable_substitution()?;
        Some(Decode {
            span: head.source().span,
            command,
            output,
            input: self.origin(self.read(site, argument)?)?,
        })
    }

    /// The assignment `value` was copied from.
    fn origin(&self, mut value: ValueKey) -> Option<ValueKey> {
        for _ in 0..MAX_COPIES {
            let site = *self.definitions.get(&value)?;
            let (_, word) = self.stored(site)?;
            if word.sole_variable_substitution().is_none() {
                return Some(value);
            }
            value = self.read(site, &word)?;
        }
        None
    }

    /// Whether the statement stores literal text in a variable other than
    /// `output`.
    fn is_unrelated_literal(&self, site: Site, output: Symbol) -> bool {
        self.stored(site).is_some_and(|(target, word)| {
            target != output
                && matches!(
                    word,
                    WordExpr::Literal { .. } | WordExpr::BracedLiteral { .. }
                )
        })
    }

    /// Each decode that repeats the one before it in `block`.
    fn repeated(&self, block: BlockId) -> Vec<(String, Span)> {
        let count = self
            .function
            .ssa
            .blocks
            .get(&block)
            .map_or(0, |block| block.statements.len());
        let mut repeated = Vec::new();
        let mut previous: Option<Decode> = None;
        for index in 0..count {
            let site = (block, index);
            if let Some(first) = &previous
                && self.is_unrelated_literal(site, first.output)
            {
                continue;
            }
            let current = self.decode(site);
            if let (Some(first), Some(second)) = (&previous, &current)
                && first.command == second.command
                && first.input == second.input
            {
                repeated.push((second.command.clone(), second.span));
            }
            previous = current;
        }
        repeated
    }
}

fn definitions(function: &FunctionUnit) -> HashMap<ValueKey, Site> {
    let mut sites = HashMap::new();
    for (&block, ssa_block) in &function.ssa.blocks {
        for (index, statement) in ssa_block.statements.iter().enumerate() {
            for (&symbol, &version) in &statement.defs {
                sites.insert((symbol, version), (block, index));
            }
        }
    }
    sites
}

/// Repeated decoding of one value within a reachable per-request block.
#[must_use]
pub fn find_repeated_decode_warnings(
    cu: &CompilationUnit,
    dialect: Option<SurfaceQuery<'_>>,
) -> Vec<IrulesCheckWarning> {
    let mut out = Vec::new();
    if !is_irules(dialect) {
        return out;
    }
    let events = EventRegistry::build();
    let registry = cu.ir_module.resolved_registry();
    let Some(source) = IrulesSourceQuery::capture(cu, registry) else {
        return out;
    };
    for function in cu.analysable_functions() {
        let Some(Knowledge::Proven(event)) = source.event(function) else {
            continue;
        };
        let entry = event.body.conditional_entry();
        let event = event.body.event();
        if !events.is_per_request(event) {
            continue;
        }
        let Some(config) = source.function_config(function) else {
            continue;
        };
        let handler = Handler {
            function,
            registry,
            metadata: source.metadata,
            config,
            definitions: definitions(function),
            points: build_point_resolve_contexts_with_entry(&function.cfg, entry, registry),
        };
        let mut blocks: Vec<_> = function.sccp.executable_blocks.iter().copied().collect();
        blocks.sort_unstable();
        for (command, span) in blocks.into_iter().flat_map(|block| handler.repeated(block)) {
            out.push(IrulesCheckWarning {
                span: function.abs_span(span),
                code: DiagCode::Irule4006,
                message: format!(
                    "`{command}` decodes the same value again in {event}. Consider reusing the first result."
                ),
                payload: IrulesCheckPayload::RepeatedDecode { command },
                replacement: None,
                fixes: Vec::new(),
            });
        }
    }
    out
}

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

//! `FunctionUnit` accessors: retained source metadata, semantic values, existence facts and source positions.

use super::{ExistencePoint, FunctionUnit};
use std::sync::Arc;
use tcl_registry::value_transfer::{AnalysisTier, DeclineReason, DomainFact, FactView};

impl FunctionUnit {
    pub(crate) fn with_body_id(
        mut self,
        id: tcl_binding::command_binding::ir::ProcedureId,
    ) -> Self {
        self.body_id = Some(id);
        self
    }

    /// Complete actual source input, independently of Native execution grants.
    #[must_use]
    pub fn source_metadata_input(&self) -> Option<&tcl_model::input::ResolvedAnalysisInput> {
        self.source_metadata_input.as_ref()
    }

    /// Borrow all typing premises from this function's genuine input.
    /// Missing input, a foreign store or inconsistent source policy declines.
    #[must_use]
    pub fn type_propagation_metadata<'a>(
        &'a self,
        registry: tcl_registry::facts::FactView<'a>,
    ) -> Option<tcl_analysis::type_infer::TypePropagationMetadata<'a>> {
        let input = self.source_metadata_input()?;
        let context = self.invocation_metadata_context(registry)?;
        let config = self.source_lexer_config();
        if config.normalized() != input.lexer_config().normalized() {
            return None;
        }
        Some(tcl_analysis::type_infer::TypePropagationMetadata {
            registry,
            context: Some(context),
            config,
            numbers: input.unit_profile().grammar.numbers,
        })
    }

    /// Exact grammar used to construct this function's source facts.
    #[must_use]
    pub const fn source_lexer_config(&self) -> tcl_lexer::LexerConfig {
        self.source_config
    }

    /// Borrow the retained generation only for its actual immutable command store.
    #[must_use]
    pub fn invocation_metadata_context<'a>(
        &'a self,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<tcl_binding::registry_invocation::InvocationMetadataContext<'a>> {
        let input = self.source_metadata_input()?;
        if self.source_config.normalized() != input.lexer_config().normalized() {
            return None;
        }
        tcl_binding::registry_invocation::InvocationMetadataContext::for_analysis_input(
            registry, input,
        )
    }

    /// Borrow source metadata only when this function and module retain the
    /// same actual availability owner and source profiles. Each producer's
    /// lexer configuration is checked independently, so a genuine nested-body
    /// BOM rule does not have to equal the file-level rule.
    #[must_use]
    pub fn invocation_metadata_context_for_module<'a>(
        &'a self,
        registry: tcl_registry::facts::FactView<'_>,
        module: &tcl_binding::command_binding::ir::Module,
    ) -> Option<tcl_binding::registry_invocation::InvocationMetadataContext<'a>> {
        let module_input = tcl_binding::registry_invocation::InvocationMetadataContext::for_module(
            registry, module,
        )?
        .source_analysis_input()?;
        let input = self.source_metadata_input()?;
        if !std::ptr::eq(
            input.borrowed_context_registry(),
            module_input.borrowed_context_registry(),
        ) || input.analyser_profile().cache_key() != module_input.analyser_profile().cache_key()
            || input.unit_profile().cache_key() != module_input.unit_profile().cache_key()
            || input.vendor_source_policy() != module_input.vendor_source_policy()
        {
            return None;
        }
        self.invocation_metadata_context(registry)
    }

    /// The module that lowered this unit's body, for a unit of `module`: a
    /// method whose heads are proved global runs a procedure of its own module.
    #[must_use]
    pub fn body_module<'a>(
        &'a self,
        module: &'a tcl_binding::command_binding::ir::Module,
    ) -> &'a tcl_binding::command_binding::ir::Module {
        self.procedure_form().map_or(module, |body| &body.module)
    }

    /// The procedure that stands for this unit's body, for a method whose heads
    /// are proved global.
    #[must_use]
    pub fn procedure_form(
        &self,
    ) -> Option<&tcl_binding::command_binding::ir_facts::GlobalCommandBody> {
        self.method_facts
            .as_deref()
            .and_then(|facts| facts.global_command_body.as_deref())
    }

    pub(super) fn with_source_metadata(
        mut self,
        input: Option<&tcl_model::input::ResolvedAnalysisInput>,
        config: tcl_lexer::LexerConfig,
    ) -> Self {
        self.source_metadata_input = input.cloned();
        self.source_config = config;
        self
    }

    /// Known contents and producer obligations for diagnostics, without erasure permission.
    /// Guarded/carrierless fixture units may have no separate semantic projection.
    #[must_use]
    pub fn semantic_values(&self) -> Option<&tcl_analysis::sccp::SemanticValueFacts> {
        self.has_original_semantic_value_owner().then_some(())?;
        self.semantic_value_projection.get(&self.cfg, &self.ssa)
    }

    /// Diagnostic knowledge keeps producers and never grants an executable replacement.
    pub fn diagnostic_value_facts(&self) -> tcl_analysis::sccp::DiagnosticValueFacts<'_> {
        self.semantic_values().map_or_else(
            || tcl_analysis::sccp::DiagnosticValueFacts::compatibility(&self.sccp),
            tcl_analysis::sccp::DiagnosticValueFacts::from_semantic,
        )
    }

    /// Correspondence to the actual immutable construction cache. Complete
    /// source metadata and positioned read ownership remain separate guards.
    pub(crate) fn has_original_semantic_value_owner(&self) -> bool {
        self.retained_semantic_value_owner
            .as_ref()
            .is_some_and(|owner| Arc::ptr_eq(owner, &self.semantic_value_projection))
    }

    /// Detach lazy values before every CFG/SSA proof transformation. Restoration,
    /// relocation and lexical rebasing all use this same lifecycle. A swapped
    /// producer remains unavailable rather than becoming a new original owner.
    pub fn invalidate_semantic_values(&mut self) {
        if !self.has_original_semantic_value_owner() {
            self.retained_semantic_value_owner = None;
            self.semantic_value_projection = Arc::default();
            return;
        }
        self.semantic_value_projection = Arc::new(self.semantic_value_projection.uncached());
        self.retained_semantic_value_owner = Some(Arc::clone(&self.semantic_value_projection));
    }

    /// Analysis constants whose implicit math calls require runtime validation.
    /// A backend may consume them only while retaining and checking the exact
    /// dependencies, independently of native compiler admission obligations.
    #[must_use]
    pub fn requires_native_math_binding_validation(&self) -> bool {
        self.cfg
            .facts
            .implicit_math_invocations
            .iter()
            .any(|call| call.reached().is_none())
            || !self.cfg.facts.required_math_invocations.is_empty()
            || !self.sccp.required_math_invocations.is_empty()
            || !self.cfg.facts.required_expression_preparations.is_empty()
            || !self.sccp.required_expression_preparations.is_empty()
    }

    /// The existence fact `symbol`'s place holds at `point`, as the
    /// registry's input view (`docs/design/compiler/value-transfers.md`
    /// § *Existence*, availability across tiers): `Domain(Existence(_))`
    /// where the run computed one, `Pending` where it never reached the
    /// point, and `Top(Unavailable(tier))` for a unit computed below the
    /// deep tier or over the complexity ceiling ([`Self::tier`]) — neither
    /// bound nor unbound, so no consumer reads it as either and every one
    /// stays silent on it.
    #[must_use]
    pub fn existence(&self, symbol: tcl_lowering::ssa::Symbol, point: ExistencePoint) -> FactView {
        if self.tier != AnalysisTier::Deep {
            return FactView::Top(DeclineReason::Unavailable(self.tier));
        }
        let fact = match point {
            ExistencePoint::Before(block, index) => {
                self.sccp.existence_before(block, index, symbol)
            }
            ExistencePoint::Exit(block) => self.sccp.existence_at_exit(block, symbol),
            ExistencePoint::Version(version) => {
                self.sccp.existence.get(&(symbol, version)).copied()
            }
        };
        fact.map_or(FactView::Pending, |fact| {
            FactView::Domain(DomainFact::Existence(fact))
        })
    }

    /// Where this function writes names it computes, as advice about a read
    /// asks it.
    #[must_use]
    pub fn authored_name_writes(
        &self,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> tcl_binding::dynamic_names::AuthoredNameWrites {
        if !self.dynamic_names.writes {
            return tcl_binding::dynamic_names::AuthoredNameWrites::default();
        }
        tcl_binding::dynamic_names::authored_name_writes_in(
            &self.cfg,
            registry,
            self.source_lexer_config(),
            |id| self.sccp.executable_blocks.contains(id),
        )
    }

    /// Whether this function's [`Self::dynamic_names`] barrier forbids any
    /// pass that *moves, folds, or deletes* a variable's value across other
    /// statements.
    ///
    /// A computed variable name (`set $name v`, `unset $n`, `[set $v]`)
    /// can create, destroy, or observe **any** variable in the frame, so no
    /// "sole reaching definition", "write-only chain", or "not referenced
    /// later" fact derived from spelled names is trustworthy anywhere in the
    /// function.  Consulted by the value-motion passes — O102 load
    /// forwarding, O104 / O130 chain folding, O119 multi-`set` packing, and
    /// O125 code sinking — which abstain for the whole function when it
    /// answers `true`, matching the abstention O109 / O126 elimination and
    /// SCCP's existence fold already apply.
    #[must_use]
    pub fn dynamic_barrier_blocks_value_motion(&self) -> bool {
        !self.dynamic_names.is_clear() || self.cfg.has_opaque_native_accesses()
    }

    /// Recover the absolute span of `span` (a span carried by this unit's
    /// `cfg`/`ssa`/`sccp`) by adding [`Self::base_offset`].  A no-op when the
    /// unit was built at its real position (`base_offset == 0`); the
    /// offset-aware seam for the memoised (offset-0) path.
    #[must_use]
    pub fn abs_span(&self, span: tcl_lexer::Span) -> tcl_lexer::Span {
        if self.base_offset == 0 {
            return span;
        }
        let s = (i64::from(span.start()) + self.base_offset).max(0);
        let e = (i64::from(span.end()) + self.base_offset).max(0);
        // `s`/`e` are clamped to `>= 0`; a value past `u32::MAX` is a degenerate
        // out-of-range offset, so saturate rather than wrap.
        let s = u32::try_from(s).unwrap_or(u32::MAX);
        let e = u32::try_from(e).unwrap_or(u32::MAX);
        tcl_lexer::Span::new(s, e)
    }

    /// Recover the absolute byte position of `pos` by adding
    /// [`Self::base_offset`] (see [`Self::abs_span`]).
    #[must_use]
    pub fn abs_pos(&self, pos: u32) -> u32 {
        if self.base_offset == 0 {
            return pos;
        }
        // Clamped to `>= 0`; saturate a degenerate out-of-range offset.
        u32::try_from((i64::from(pos) + self.base_offset).max(0)).unwrap_or(u32::MAX)
    }

    /// The statement and word of this unit whose source range is `span`
    /// (absolute, as [`Self::abs_span`] gives it), when a call in a block
    /// the solver reached wrote it: the address
    /// [`crate::value_queries::proven_word_value`] reads. A word is matched
    /// by its whole range or by its representative token's, `0` being the
    /// command's own.
    #[must_use]
    pub fn word_at(
        &self,
        span: tcl_lexer::Span,
    ) -> Option<(crate::value_queries::StatementId, usize)> {
        let mut blocks: Vec<tcl_binding::command_binding::cfg::BlockId> =
            self.sccp.executable_blocks.iter().copied().collect();
        blocks.sort_unstable();
        blocks.into_iter().find_map(|block| {
            let statements = &self.cfg.blocks.get(&block)?.statements;
            statements
                .iter()
                .enumerate()
                .find_map(|(index, statement)| {
                    let tcl_binding::command_binding::ir::Statement::Call {
                        tokens: Some(tokens),
                        ..
                    } = statement
                    else {
                        return None;
                    };
                    if tokens.synthetic.is_some() {
                        return None;
                    }
                    let word = (0..tokens.argv.len().max(tokens.word_exprs.len())).find(|&at| {
                        tokens
                            .word_exprs
                            .get(at)
                            .is_some_and(|word| self.abs_span(word.source().span) == span)
                            || tokens
                                .argv
                                .get(at)
                                .is_some_and(|&token| self.abs_span(token) == span)
                    })?;
                    Some((crate::value_queries::StatementId { block, index }, word))
                })
        })
    }

    /// Selected successful definitions at the original statement boundary.
    /// Alias registration and destruction are not value-producing writes.
    #[must_use]
    pub fn original_definition_places(
        &self,
        block: tcl_binding::command_binding::cfg::BlockId,
        index: usize,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Vec<tcl_names::place::Place> {
        let Some(metadata) = self.invocation_metadata_context(registry) else {
            return Vec::new();
        };
        let Some(tokens) =
            tcl_lowering::ssa::SsaSourceView::at_statement(&self.ssa, block, index).source_tokens()
        else {
            return Vec::new();
        };
        let Some(binding) = &tokens.facts.source_binding else {
            return Vec::new();
        };
        let Some(normal) =
            tcl_binding::registry_invocation::normal_transfer_invocation_with_metadata_context(
                registry,
                Some(metadata),
                tokens,
            )
        else {
            return Vec::new();
        };
        if normal
            .variable_traits()
            .contains(tcl_registry::Traits::DESTROYS_VARIABLE)
            || normal.variable_alias_transitions().next().is_some()
        {
            return Vec::new();
        }
        normal
            .definition_places(&binding.variable_context, registry)
            .into_iter()
            .filter(|place| {
                if place.dynamic {
                    return false;
                }
                if !place.observed {
                    return true;
                }
                // A destination before variable callbacks is only a possible
                // definition. Retain an observed store's exact normal physical
                // successor; an error-only callback supplies no such world.
                binding.normal_variable_continuation().is_some_and(|after| {
                    after.captured_contents_presence(place)
                        == tcl_binding::var_resolve::ContentsPresence::Defined
                        && place.cell.as_ref().is_some_and(|cell| {
                            cell.generation != tcl_names::place::CellGeneration::Unknown
                                && after
                                    .generations
                                    .get(&tcl_binding::var_resolve::cell_key(place))
                                    .copied()
                                    .unwrap_or(tcl_names::place::CellGeneration::Incoming)
                                    == cell.generation
                        })
                })
            })
            .collect()
    }

    /// Original root-special-variable key of the exact cell defined here.
    #[must_use]
    pub fn special_variable_definition(
        &self,
        definition: &tcl_lowering::def_use::DefSite,
        cell: &tcl_names::variable::VariableCellKey,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<String> {
        let block = self.cfg.block_id(&definition.block)?;
        let index = usize::try_from(definition.statement_index).ok()?;
        self.original_definition_places(block, index, registry)
            .iter()
            .find_map(|place| {
                (tcl_binding::var_resolve::canonical_binding_value_key(place).as_ref()
                    == Some(cell))
                .then(|| {
                    tcl_binding::var_resolve::root_namespace_variable_simple_name(place)
                        .map(str::to_owned)
                })
                .flatten()
            })
    }

    /// Whether the store at `definition` writes a special variable whose value
    /// the runtime consumes (`tcl_precision` on 8.x, `auto_path`, `env`, …), so
    /// it is never dead even when the script never reads it back.
    #[must_use]
    pub fn writes_externally_read_special_variable(
        &self,
        definition: &tcl_lowering::def_use::DefSite,
        cell: &tcl_names::variable::VariableCellKey,
        registry: tcl_registry::facts::FactView<'_>,
        dialect: Option<tcl_dialect::model::SurfaceQuery<'_>>,
    ) -> bool {
        self.special_variable_definition(definition, cell, registry)
            .is_some_and(|simple| registry.is_externally_read(&simple, dialect))
    }
}

impl tcl_binding::command_binding::OriginalFunctionMetadataOwner for FunctionUnit {
    fn source_metadata_input(&self) -> Option<&tcl_model::input::ResolvedAnalysisInput> {
        Self::source_metadata_input(self)
    }
    fn has_invocation_metadata_context(&self, registry: tcl_registry::facts::FactView<'_>) -> bool {
        self.invocation_metadata_context(registry).is_some()
    }
    fn source_lexer_config(&self) -> tcl_lexer::LexerConfig {
        Self::source_lexer_config(self)
    }
}

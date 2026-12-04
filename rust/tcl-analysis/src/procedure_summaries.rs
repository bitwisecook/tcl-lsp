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

//! The callee summaries a lattice run reads at a call to a procedure of its
//! module, and the records they answer with. The module's summaries are
//! built from whole units; a run only reads them through
//! [`ProcedureSummaries`].

use std::rc::Rc;

use crate::sccp::{AnalysisBody, BuiltinFoldInputs, FoldTrust};
use crate::value_transfer::ExistenceStep;
use tcl_binding::command_binding::cfg::Function as CfgFunction;
use tcl_binding::command_binding::ir::{CommandTokens, ProcedureId, Statement};
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::registry_invocation::ResolvedStatementInvocation;
use tcl_registry::ResolvedInvocation;
use tcl_registry::value_transfer::{ExactValue, Existence, ParameterDefault};

/// A visitor over one selected original operation and its resolved
/// invocation; `Some(())` where it produced an answer.
pub type OperationVisitor<'v> =
    dyn FnMut(&ResolvedStatementInvocation, &ResolvedInvocation<'_, '_>) -> Option<()> + 'v;

/// The module's procedures as a lattice run reads them: their parameters
/// and defaults, whether a name still denotes one, their transfer summaries
/// and re-runs, and the original source the module retained for them.
pub trait ProcedureSummaries {
    /// The revision every summary rides on.
    fn revision(&self) -> u64;
    /// The body `cfg` is the flow graph of, where it is one of the module's.
    fn body_for_cfg(&self, cfg: &CfgFunction) -> Option<AnalysisBody>;
    /// The default `info default` reads for `procedure`'s `parameter`, the
    /// procedure named from `original`: its value, none, or unknown.
    fn parameter_default(
        &self,
        original: Option<&CommandTokens>,
        names: (&str, &str),
        trust: FoldTrust,
    ) -> ParameterDefault;
    /// What a call with `words` to `callee` does to the places its `Name`
    /// arguments name.
    fn call_transfer(&self, callee: &ProcedureId, words: &[Option<&str>]) -> Option<CallTransfer>;
    /// The step each place outside its frame `callee` may write takes.
    fn outer_steps(&self, callee: &ProcedureId) -> Option<Vec<(String, ExistenceStep)>>;
    /// The parameters of the procedure `qname` names.
    fn params_of(&self, qname: &ProcedureId) -> Option<&[String]>;
    /// `callee`'s `Name` links: each such parameter's index and the local
    /// its body links to the place it names.
    fn links(&self, callee: &ProcedureId) -> Option<Vec<(usize, String)>>;
    /// The values a call with `arguments` gives `callee`'s parameters.
    fn parameter_values(
        &self,
        callee: &ProcedureId,
        arguments: &[Option<ExactValue>],
    ) -> Option<Vec<Option<ExactValue>>>;
    /// A re-run of `callee`'s body under what one call gives it.
    fn rerun(
        &self,
        callee: &ProcedureId,
        seeds: RerunSeeds<'_>,
        stance: RerunStance<'_>,
    ) -> Option<Rc<Rerun>>;
    /// The procedure call `tokens` selects, where its binding stands under
    /// `trust`.
    fn resolve_call_at(
        &self,
        tokens: &CommandTokens,
        trust: FoldTrust,
    ) -> Option<ProcedureCall<'_>>;
    /// The literal arguments of `call`, where every word is one.
    fn original_call_arguments(&self, call: &ProcedureCall<'_>) -> Option<Vec<Option<String>>>;
    /// The original tokens of `statement` in the body `body_id` names.
    fn original_statement_tokens(
        &self,
        body_id: Option<ProcedureId>,
        statement: &Statement,
    ) -> Option<CommandTokens>;
    /// The original expression `expression` of `parent`, at `base`.
    fn original_expression(
        &self,
        parent: &CommandTokens,
        expression: &tcl_expr::ast::ExprNode,
        base: Option<u32>,
    ) -> Option<OriginalSummaryExpression>;
    /// The original command substitution of `expression` at `start..=end`.
    fn original_expression_substitution(
        &self,
        expression: &OriginalSummaryExpression,
        script: &str,
        start: u32,
        end: u32,
    ) -> Option<OriginalSummaryScript>;
    /// The original command substitution of `parent` at `site`.
    fn original_substitution(
        &self,
        parent: &CommandTokens,
        site: &tcl_source::words::SourceSite,
        script: &str,
    ) -> Option<OriginalSummaryScript>;
    /// The original body script `parent` passes as its `argument`.
    fn original_body(
        &self,
        parent: &CommandTokens,
        argument: usize,
        script: &str,
    ) -> Option<OriginalSummaryScript>;
    /// Whether the module retained native source for its procedures.
    fn has_original_native_source(&self) -> bool;
    /// Why the native value gate refuses `tokens`; `None` where it admits the
    /// command or no native source is retained.
    fn original_native_value_refusal(
        &self,
        tokens: &CommandTokens,
        writes_land: bool,
    ) -> Option<NativeValueRefusal>;
    /// Visit the selected original operation of `tokens` under the module's
    /// complete point metadata; `None` where there is none or `visit`
    /// answers none.
    fn visit_original_operation(
        &self,
        tokens: &CommandTokens,
        visit: &mut OperationVisitor<'_>,
    ) -> Option<()>;
    /// Visit the native store operation of `tokens` in the body `body`.
    fn visit_original_native_store(
        &self,
        body: Option<ProcedureId>,
        tokens: &CommandTokens,
        defs: &[(String, tcl_lowering::ssa::ValueKey)],
        ssa: &tcl_lowering::ssa::SsaFunction,
        visit: &mut OperationVisitor<'_>,
    ) -> Option<()>;
    /// Visit the native value operation of `tokens`.
    fn visit_original_native_value(
        &self,
        tokens: &CommandTokens,
        writes_land: bool,
        visit: &mut OperationVisitor<'_>,
    ) -> Option<()>;
}

/// Run `apply` once through `visit`, keeping its answer.
fn visit_once<T>(
    apply: impl FnOnce(&ResolvedStatementInvocation, &ResolvedInvocation<'_, '_>) -> Option<T>,
    visit: impl FnOnce(&mut OperationVisitor<'_>) -> Option<()>,
) -> Option<T> {
    let mut apply = Some(apply);
    let mut answer = None;
    let visited = visit(&mut |operation, schema| {
        answer = apply.take()?(operation, schema);
        answer.as_ref().map(|_| ())
    });
    visited.and(answer)
}

impl dyn ProcedureSummaries + '_ {
    /// Borrow the selected original operation and its effective source argv
    /// under the module's complete point metadata. This is conditional value
    /// modelling, independently of Native execution and observer permissions.
    pub(crate) fn with_original_operation<T>(
        &self,
        tokens: &CommandTokens,
        apply: impl FnOnce(&ResolvedStatementInvocation, &ResolvedInvocation<'_, '_>) -> Option<T>,
    ) -> Option<T> {
        visit_once(apply, |visit| self.visit_original_operation(tokens, visit))
    }

    /// [`Self::with_original_operation`] for the native store of `tokens`.
    pub(crate) fn with_original_native_store<T>(
        &self,
        body: Option<ProcedureId>,
        tokens: &CommandTokens,
        defs: &[(String, tcl_lowering::ssa::ValueKey)],
        ssa: &tcl_lowering::ssa::SsaFunction,
        apply: impl FnOnce(&ResolvedStatementInvocation, &ResolvedInvocation<'_, '_>) -> Option<T>,
    ) -> Option<T> {
        visit_once(apply, |visit| {
            self.visit_original_native_store(body, tokens, defs, ssa, visit)
        })
    }

    /// [`Self::with_original_operation`] for the native value of `tokens`.
    pub(crate) fn with_original_native_value<T>(
        &self,
        tokens: &CommandTokens,
        writes_land: bool,
        apply: impl FnOnce(&ResolvedStatementInvocation, &ResolvedInvocation<'_, '_>) -> Option<T>,
    ) -> Option<T> {
        visit_once(apply, |visit| {
            self.visit_original_native_value(tokens, writes_land, visit)
        })
    }
}

/// A selected source call and its same-owner effective operands. Neither the
/// declaration nor this conditional join establishes Native Normal completion.
pub struct ProcedureCall<'a> {
    /// The called procedure's identity.
    pub id: tcl_binding::command_binding::ir::ProcedureId,
    /// The called procedure.
    pub procedure: &'a tcl_binding::command_binding::ir::Procedure,
    /// The call's effective operands.
    pub arguments: tcl_binding::registry_invocation::EffectiveCommandWords,
}

impl ProcedureCall<'_> {
    /// The call's arguments, each its literal text where it is one.
    #[must_use]
    pub fn literal_arguments(
        &self,
        module: &tcl_binding::command_binding::ir::Module,
    ) -> Option<Vec<Option<String>>> {
        if self.arguments.words.iter().any(|word| {
            matches!(
                word,
                tcl_source::words::WordExpr::Expand { .. }
                    | tcl_source::words::WordExpr::Opaque { .. }
            )
        }) {
            return None;
        }
        Some(
            (0..self.arguments.words.len().checked_sub(1)?)
                .map(|index| {
                    self.arguments.argument_literal(
                        index,
                        module.native_lexer_config().escapes,
                        module.word_values(),
                    )
                })
                .collect(),
        )
    }
}

/// Original child words retained by the same Module and parent invocation.
/// This source inventory grants no Native entry or completion authority.
#[derive(Clone)]
pub struct OriginalSummaryScript {
    text: String,
    base: u32,
    commands: Vec<CommandTokens>,
}

impl OriginalSummaryScript {
    /// The child script `text`, at `base` in its document, and the
    /// commands the same Module retained for it.
    #[must_use]
    pub const fn new(text: String, base: u32, commands: Vec<CommandTokens>) -> Self {
        Self {
            text,
            base,
            commands,
        }
    }
    pub(crate) fn text(&self) -> &str {
        &self.text
    }
    pub(crate) const fn base(&self) -> u32 {
        self.base
    }
    pub(crate) fn command_at(&self, offset: u32) -> Option<&CommandTokens> {
        let mut found = self.commands.iter().filter(|tokens| {
            tokens
                .source_binding()
                .and_then(|binding| binding.invocation_site())
                .is_some_and(|site| site.offset == offset)
        });
        let first = found.next()?;
        found.all(|next| next == first).then_some(first)
    }
}

/// A complete selected original expression and its existing parent point.
/// It grants only child source correspondence, never Native completion.
#[derive(Clone)]
pub struct OriginalSummaryExpression {
    /// The parent command the expression is a word of.
    pub parent: CommandTokens,
    /// The expression's offset in its document.
    pub base: u32,
}

/// Why a nested command in value position was refused before its route ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeValueRefusal {
    /// A write role whose store does not land in the ordered state.
    StatefulNested,
    /// A read of a place nothing proves.
    NotExact,
    /// Anything else the gate refuses.
    Unsupported,
}

/// What one call gives a re-run of its callee: each parameter's value, where
/// exact, and each `Name` link's place — its value, where exact, and its
/// existence — in [`ProcedureSummaries::links`] order.
pub type RerunSeeds<'s> = (
    &'s [Option<ExactValue>],
    &'s [(Option<ExactValue>, Existence)],
);

/// A re-run of a procedure's body under what one call gives it
/// ([`ProcedureSummaries::rerun`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Rerun {
    /// The value every normal exit returns, where they agree.
    pub result: Option<ExactValue>,
    /// Whether a normal exit is reached: where none is, the call never
    /// completes normally.
    pub completes: bool,
    /// Whether the run decided that a call so seeded completes at those
    /// exits: every parameter and every place it was seeded with exact, no
    /// statement raising beside them and every call it applied decided in
    /// turn ([`crate::sccp::RunCompletion::is_decided`]).
    pub decided: bool,
    /// Each `Name` link's place where the normal exits leave it, in
    /// [`ProcedureSummaries::links`] order.
    pub places: Vec<PlaceAfter>,
}

/// One caller place where a re-run's normal exits leave it.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaceAfter {
    /// Its existence, joined over the exits; `None` where no exit states
    /// it.
    pub existence: Option<Existence>,
    /// The value every exit leaves in it, where they agree.
    pub value: Option<ExactValue>,
}

/// What a re-run is solved under: its caller's value semantics, and the
/// registry, mutation facts and trust a fold is gated by.
#[derive(Clone, Copy)]
pub struct RerunStance<'s> {
    /// The value semantics.
    pub policy: tcl_values::expr::FoldPolicy,
    /// The fold inputs.
    pub folds: BuiltinFoldInputs<'s>,
}

/// What a call does to the places its `Name` arguments name
/// ([`ProcedureSummaries::call_transfer`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallTransfer {
    /// The call never completes normally: the callee's parameters reject
    /// its word count, or the callee never completes normally.
    Never,
    /// Each place, with the step the callee's outcomes on it compose to.
    Places(Vec<(String, ExistenceStep)>),
}

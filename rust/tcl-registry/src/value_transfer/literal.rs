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

//! Analysis inputs over literal words alone: the shape a `const_fold`
//! callback sees, so a shipped folder can be the route it names rather
//! than a second implementation beside it.

use tcl_dialect::{DialectProfile, TclVersion};

use crate::arg_role::ArgRole;
use crate::invocation_words::InvocationWordKind;

use super::CommandSemantics;
use super::answers::{EvalAnswer, ExactValue, ExactValueOrUnavailable, Existence};
use super::context::{AnalysisContext, BindingIdentity, Budget};
use super::decline::{AnalysisTier, DeclineReason};
use super::inputs::{
    AnalysisInputs, BodyRegion, DomainFact, EvaluationState, FactDomain, FactView,
    InvocationLayout, OperandId, OperandView, PlaceRef, ResolvedInvocationView, WordPart,
    WordStructure,
};

/// Inputs over literal words: every operand is exact, a place has only the
/// prior value and existence the caller gives it, and the context is
/// detached under the given profile.
pub struct LiteralInputs<'a> {
    view: ResolvedInvocationView<'a>,
    context: AnalysisContext,
    priors: Vec<(String, ExactValue)>,
    /// The existence facts the caller gives places, by name.
    existences: Vec<(String, Existence)>,
    /// The operands' substitution structures, as the caller read them.
    structures: Vec<(OperandId, WordStructure)>,
    /// The operands the caller does not prove a value for.
    unproven: Vec<OperandId>,
}

impl<'a> LiteralInputs<'a> {
    /// The invocation `command ?subcommand? args…` over literal words, in
    /// the resolver's coordinate system (the subcommand word is operand
    /// 0 when there is one).
    #[must_use]
    pub fn new(
        command: &'a str,
        subcommand: Option<&'a str>,
        args: &[&'a str],
        profile: Option<&'static DialectProfile>,
    ) -> Self {
        let operands = subcommand
            .into_iter()
            .chain(args.iter().copied())
            .map(|text| OperandView {
                text,
                kind: InvocationWordKind::Literal,
                role: None,
            })
            .collect();
        Self {
            view: ResolvedInvocationView {
                canonical_command: command,
                subcommand,
                form: None,
                layout: InvocationLayout::Source,
                operands,
                argument_offset: usize::from(subcommand.is_some()),
                arity: None,
            },
            context: AnalysisContext::detached(profile),
            priors: Vec::new(),
            existences: Vec::new(),
            structures: Vec::new(),
            unproven: Vec::new(),
        }
    }

    /// Retain the caller's complete analytical context, including its selected
    /// grammar. This does not prove a literal's evaluation or a native handler.
    #[must_use]
    pub fn with_context(mut self, context: AnalysisContext) -> Self {
        self.context = context;
        self
    }

    /// Operand `id` as a brace-quoted word: its structure is its text as one
    /// literal run from offset 1, past the opening brace — what a template
    /// plan decomposes. An operand given no structure has none.
    #[must_use]
    pub fn with_braced(self, id: OperandId) -> Self {
        self.with_literal(id, true, false)
    }

    /// Operand `id` as a double-quoted word with nothing to substitute: its
    /// text as one literal run from offset 1, past the opening quote.
    #[must_use]
    pub fn with_quoted(self, id: OperandId) -> Self {
        self.with_literal(id, false, true)
    }

    /// Operand `id` as a bare word with nothing to substitute: its text as
    /// one literal run from offset 0.
    #[must_use]
    pub fn with_bare(self, id: OperandId) -> Self {
        self.with_literal(id, false, false)
    }

    /// Operand `id`'s text as one literal run, delimited as said.
    fn with_literal(self, id: OperandId, braced: bool, quoted: bool) -> Self {
        let text = self.view.operand(id).map_or("", |operand| operand.text);
        let start = u32::from(braced || quoted);
        let end = u32::try_from(text.len()).map_or(u32::MAX, |len| len.saturating_add(start));
        let structure = WordStructure {
            braced,
            quoted,
            parts: vec![WordPart::Literal {
                span: tcl_lexer::Span::new(start, end),
                text: text.to_owned(),
            }],
        };
        self.with_structure(id, structure)
    }

    /// Operand `id`'s substitution structure as the caller read it from
    /// the source.
    #[must_use]
    pub fn with_structure(mut self, id: OperandId, structure: WordStructure) -> Self {
        self.structures.push((id, structure));
        self
    }

    /// Operand `id` as a word whose value the caller does not prove — one
    /// the parser substitutes: its fact is unavailable, whatever its
    /// spelling.
    #[must_use]
    pub fn with_unproven(mut self, id: OperandId) -> Self {
        self.unproven.push(id);
        self
    }

    #[cfg(test)]
    pub(super) fn with_dynamic(mut self, id: OperandId) -> Self {
        if let Some(operand) = self.view.operands.get_mut(id.0) {
            operand.kind = InvocationWordKind::Dynamic;
        }
        self.unproven.push(id);
        self
    }

    /// The value the scalar place `name` holds before the invocation runs.
    #[must_use]
    pub fn with_prior(mut self, name: &str, value: ExactValue) -> Self {
        self.priors.push((name.to_owned(), value));
        self
    }

    /// What the place `name` is before the invocation runs — unbound, or
    /// bound as a scalar or an array — as the existence rung would prove it,
    /// for a route whose outcome turns on it: a write to an array raises,
    /// and so does an unset of an absent name.
    #[must_use]
    pub fn with_existence(mut self, name: &str, existence: Existence) -> Self {
        self.existences.push((name.to_owned(), existence));
        self
    }

    /// The role the resolver gives operand `id` — the registry's
    /// `arg_indices_for_role` answer for the same words — so a
    /// specialisation that finds its places by role can run here.
    #[must_use]
    pub fn with_role(mut self, id: OperandId, role: ArgRole) -> Self {
        if let Some(operand) = self.view.operands.get_mut(id.0) {
            operand.role = Some(role);
        }
        self
    }
}

impl AnalysisInputs for LiteralInputs<'_> {
    fn invocation(&self) -> &ResolvedInvocationView<'_> {
        &self.view
    }

    fn operand(&self, id: OperandId, domain: FactDomain) -> FactView {
        if domain != FactDomain::ExactValue {
            return FactView::Top(DeclineReason::Unavailable(AnalysisTier::Structure));
        }
        if self.unproven.contains(&id) {
            return FactView::Top(DeclineReason::NotExact);
        }
        match self.view.operand(id) {
            Some(operand) => FactView::Exact(ExactValue::from_literal(operand.text), None),
            None => FactView::Top(DeclineReason::NotExact),
        }
    }

    fn place(&self, id: OperandId) -> Result<PlaceRef, DeclineReason> {
        self.view
            .operand(id)
            .map(|operand| PlaceRef::scalar(operand.text))
            .ok_or(DeclineReason::NotExact)
    }

    fn variable(&self, _name: &str, domain: FactDomain) -> FactView {
        // No SSA stands behind a literal word, so no other domain's fact is
        // computed here: `Unavailable`, which no consumer reads as unbound.
        if domain != FactDomain::ExactValue {
            return FactView::Top(DeclineReason::Unavailable(AnalysisTier::Structure));
        }
        FactView::Top(DeclineReason::NotExact)
    }

    fn prior_store(&self, place: &PlaceRef, domain: FactDomain) -> FactView {
        if domain == FactDomain::Existence
            && !place.is_element()
            && let Some((_, existence)) =
                self.existences.iter().find(|(name, _)| *name == place.name)
        {
            return FactView::Domain(DomainFact::Existence(*existence));
        }
        if domain != FactDomain::ExactValue {
            return FactView::Top(DeclineReason::Unavailable(AnalysisTier::Structure));
        }
        self.priors
            .iter()
            .find(|(name, _)| *name == place.name)
            .map_or(FactView::Top(DeclineReason::NotExact), |(_, value)| {
                FactView::Exact(value.clone(), None)
            })
    }

    fn word_structure(&self, id: OperandId) -> Result<WordStructure, DeclineReason> {
        self.structures
            .iter()
            .find(|(held, _)| *held == id)
            .map(|(_, structure)| structure.clone())
            .ok_or(DeclineReason::Unsupported)
    }

    fn body(&self, _id: OperandId) -> Result<BodyRegion, DeclineReason> {
        Err(DeclineReason::Unsupported)
    }

    fn nested(&self, _script: &str, _state: &mut EvaluationState) -> EvalAnswer {
        EvalAnswer::Declined(DeclineReason::Unsupported)
    }

    fn math_function(&self, _name: &str) -> Result<BindingIdentity, DeclineReason> {
        Err(DeclineReason::Unsupported)
    }

    fn context(&self) -> &AnalysisContext {
        &self.context
    }
}

thread_local! {
    static DECLARED_SCRIPT_ENCODING: std::cell::Cell<tcl_cmd_core::encoding::ScriptEncoding> =
        const { std::cell::Cell::new(tcl_cmd_core::encoding::ScriptEncoding::Auto) };
}

/// Run `fold` with `encoding` as the declared script encoding of every
/// [`evaluate_literal`] it reaches. A registry const-fold hook receives only
/// the release (`VersionedConstFoldFn`), so the caller that knows the
/// document's declared encoding supplies it around the hook; the previous
/// value is restored afterwards, so nested and unrelated folds keep theirs.
pub fn with_declared_script_encoding<R>(
    encoding: tcl_cmd_core::encoding::ScriptEncoding,
    fold: impl FnOnce() -> R,
) -> R {
    struct Restore(tcl_cmd_core::encoding::ScriptEncoding);
    impl Drop for Restore {
        fn drop(&mut self) {
            DECLARED_SCRIPT_ENCODING.set(self.0);
        }
    }
    let _restore = Restore(DECLARED_SCRIPT_ENCODING.replace(encoding));
    fold()
}

/// Run a pure route over literal words, as a `const_fold` callback does:
/// the exact result's text when the route evaluates without stores under
/// `version`'s profile — or, with no version, under the answer every
/// modelled release gives — and `None` for every decline. The script encoding is the one a
/// surrounding [`with_declared_script_encoding`] declared, else `Auto`.
#[must_use]
pub fn evaluate_literal(
    semantics: &dyn CommandSemantics,
    command: &str,
    subcommand: Option<&str>,
    args: &[&str],
    version: Option<TclVersion>,
) -> Option<String> {
    let profile = version.and_then(|v| DialectProfile::find(v.dialect_profile_name()));
    let mut inputs = LiteralInputs::new(command, subcommand, args, profile);
    inputs.context.script_encoding = DECLARED_SCRIPT_ENCODING.get();
    match semantics.evaluate(&inputs, &mut Budget::evaluation()) {
        EvalAnswer::Evaluated(outcome) if !outcome.has_stores() => match outcome.result {
            ExactValueOrUnavailable::Exact(value) => String::from_utf8(value.bytes).ok(),
            ExactValueOrUnavailable::Unavailable(_) => None,
        },
        EvalAnswer::Pending | EvalAnswer::Declined(_) | EvalAnswer::Evaluated(_) => None,
    }
}

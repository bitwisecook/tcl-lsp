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

//! The completion statics of `error`, `break`, `continue`, `return`, `catch`
//! and `try` over the registry's completion vocabulary.

use tcl_dialect::TclVersion;
use tcl_dialect::model::SpecSurface;

use tcl_registry::arg_role::ArgRole;
use tcl_registry::clause_grammar::{ClauseGrammarSpec, ClausePlan, ClauseRowId};
use tcl_registry::completion::{CompletionCode, CompletionCodeDomain};
use tcl_registry::frame_effect::FrameLevel;
use tcl_registry::invocation_words::InvocationWordKind;
use tcl_registry::types::TclType;

use super::destructure::unavailable;
use tcl_registry::value_transfer::CommandSemantics;
use tcl_registry::value_transfer::answers::{
    Binder, BinderName, BindingKind, BodyPlan, CompletionOutcome, CompletionPath,
    CompletionProtocol, DependencyEvidence, EvalAnswer, ExactValue, ExactValueOrUnavailable,
    Existence, ExistenceOutcome, ExistenceTransfer, FactBounds, HandlerPlan, InvocationOutcome,
    PlanAnswer, Reconcile, RouteIdentity, SegmentFacts, StoreOutcome, TransferAnswer, TypeFacts,
};
use tcl_registry::value_transfer::completion::{
    ReturnDecoding, ReturnUnknown, ReturnWord, decode_return_in_context,
};
use tcl_registry::value_transfer::const_ops::TargetSemantics;
use tcl_registry::value_transfer::context::Budget;
use tcl_registry::value_transfer::decline::{DeclineReason, NoRouteReason};
use tcl_registry::value_transfer::inputs::{
    AnalysisInputs, DomainFact, EvaluationState, FactDomain, FactView, NestedPolicy, OperandId,
    TargetId, WrittenPlace, written_in,
};
use tcl_registry::value_transfer::route::{EvalRoute, NativeEvalId};

const REVISION: u64 = 1;

/// `error message ?info? ?code?`: the `TCL_ERROR` completion. The message
/// is the command's first word and the `-errorcode` its third, `NONE` where
/// none is given (measured, 8.4 to 9.1); a word the analysis does not prove
/// leaves its field unproven, and the completion stays certain. The command
/// stores nothing, so the error is raised after no store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ErrorSemantics;

/// `error`.
pub static ERROR: ErrorSemantics = ErrorSemantics;

impl ErrorSemantics {
    /// A word's exact text, or the field's unproven stand-in; a word the
    /// solver has not reached is the whole answer's `Pending`.
    fn field(input: &dyn AnalysisInputs, at: usize) -> Result<ExactValueOrUnavailable, EvalAnswer> {
        match input.operand(OperandId(at), FactDomain::ExactValue) {
            FactView::Exact(value, _) => Ok(value.as_str().map_or_else(
                |_| ExactValueOrUnavailable::unproven_string(),
                ExactValueOrUnavailable::exact_text,
            )),
            FactView::Pending => Err(EvalAnswer::Pending),
            FactView::Finite(..) => Err(EvalAnswer::Declined(DeclineReason::CorrelatedSets)),
            FactView::Domain(_) | FactView::Top(_) => {
                Ok(ExactValueOrUnavailable::unproven_string())
            }
        }
    }
}

impl CommandSemantics for ErrorSemantics {
    fn identity(&self) -> &'static str {
        NativeEvalId::ErrorRaise.as_str()
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::Direct {
            id: NativeEvalId::ErrorRaise,
        }
    }

    fn evaluate(&self, input: &dyn AnalysisInputs, _budget: &mut Budget) -> EvalAnswer {
        let words = input.invocation().operands.len();
        // Another count is `wrong # args`, which the route does not word.
        if !(1..=3).contains(&words) {
            return EvalAnswer::Declined(DeclineReason::Unsupported);
        }
        let message = match Self::field(input, 0) {
            Ok(message) => message,
            Err(answer) => return answer,
        };
        let error_code = if words == 3 {
            match Self::field(input, 2) {
                Ok(code) => code,
                Err(answer) => return answer,
            }
        } else {
            ExactValueOrUnavailable::exact_text("NONE")
        };
        completed(
            NativeEvalId::ErrorRaise,
            CompletionOutcome::Error {
                written: 0,
                message,
                error_code,
            },
            ExactValueOrUnavailable::unproven_string(),
        )
    }
}

/// The answer of a route whose whole effect is its completion: no store,
/// the completion and the result it gives.
fn completed(
    id: NativeEvalId,
    completion: CompletionOutcome,
    result: ExactValueOrUnavailable,
) -> EvalAnswer {
    EvalAnswer::Evaluated(Box::new(InvocationOutcome {
        completion,
        nested_writes: Vec::new(),
        result,
        ordered_stores: Vec::new(),
        types: TypeFacts::default(),
        evidence: DependencyEvidence {
            route: Some(RouteIdentity {
                route: EvalRoute::Direct { id },
                implementation: id.as_str(),
                revision: REVISION,
            }),
            ..DependencyEvidence::default()
        },
    }))
}

/// `break` and `continue`: the completion with the code of the same name
/// at level 0 and the empty result, after no store. The commands take no
/// word, and a word is `wrong # args`, which the route does not word.
fn loop_control(input: &dyn AnalysisInputs, id: NativeEvalId, code: CompletionCode) -> EvalAnswer {
    if !input.invocation().operands.is_empty() {
        return EvalAnswer::Declined(DeclineReason::Unsupported);
    }
    completed(
        id,
        CompletionOutcome::Code {
            code,
            level: 0,
            result: ExactValueOrUnavailable::exact_text(""),
        },
        ExactValueOrUnavailable::exact_text(""),
    )
}

/// `break`: `TCL_BREAK` at level 0, which `catch` reports as 3 and a loop
/// absorbs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BreakSemantics;

/// `break`.
pub static BREAK: BreakSemantics = BreakSemantics;

impl CommandSemantics for BreakSemantics {
    fn identity(&self) -> &'static str {
        NativeEvalId::BreakComplete.as_str()
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::Direct {
            id: NativeEvalId::BreakComplete,
        }
    }

    fn evaluate(&self, input: &dyn AnalysisInputs, _budget: &mut Budget) -> EvalAnswer {
        loop_control(input, NativeEvalId::BreakComplete, CompletionCode::Break)
    }
}

/// `continue`: `TCL_CONTINUE` at level 0, which `catch` reports as 4 and a
/// loop absorbs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContinueSemantics;

/// `continue`.
pub static CONTINUE: ContinueSemantics = ContinueSemantics;

impl CommandSemantics for ContinueSemantics {
    fn identity(&self) -> &'static str {
        NativeEvalId::ContinueComplete.as_str()
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::Direct {
            id: NativeEvalId::ContinueComplete,
        }
    }

    fn evaluate(&self, input: &dyn AnalysisInputs, _budget: &mut Budget) -> EvalAnswer {
        loop_control(
            input,
            NativeEvalId::ContinueComplete,
            CompletionCode::Continue,
        )
    }
}

/// `return ?option value ...? ?result?`: the completion its options give,
/// after no store, as [`decode_return`] reads them — the decoding the
/// lowering, the CFG and the registry's completion queries read too. At a
/// positive level the completion is the pending one a procedure or `catch`
/// consumes ([`CompletionOutcome::Code`]); at level 0 it is the code itself —
/// a normal completion for `ok`, the error for `error`, carrying the
/// `-errorcode` word where one is given. Options the release rejects are an
/// error whose message the route does not word.
///
/// A word the solver has not reached makes the answer pending. Exact options
/// dictionaries are merged by the shared decoder. A required computed word,
/// an unresolved native width or a source/compiler disagreement declines. The
/// result is exact where its selected original word is, and unproven otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReturnSemantics;

/// `return`.
pub static RETURN: ReturnSemantics = ReturnSemantics;

impl ReturnSemantics {
    fn evaluate_return(input: &dyn AnalysisInputs) -> EvalAnswer {
        let count = input.invocation().operands.len();
        // The option words, which the decoding reads: every word before a
        // lone last one.
        let mut options = Vec::with_capacity(count);
        for at in 0..count - count % 2 {
            options.push(match input.operand(OperandId(at), FactDomain::ExactValue) {
                FactView::Exact(value, _) => value.as_str().ok().map(str::to_owned),
                FactView::Pending => return EvalAnswer::Pending,
                FactView::Finite(..) => return EvalAnswer::Declined(DeclineReason::CorrelatedSets),
                FactView::Domain(_) | FactView::Top(_) => None,
            });
        }
        let text = |at: usize| options.get(at).and_then(Option::as_deref);
        let returned = match decode_return_in_context(input.context(), count, |at| {
            text(at).map_or(ReturnWord::Unknown, ReturnWord::Text)
        }) {
            ReturnDecoding::Completes(returned) => returned,
            ReturnDecoding::Rejects => {
                return completed(
                    NativeEvalId::ReturnComplete,
                    CompletionOutcome::error_unproven(0),
                    ExactValueOrUnavailable::unproven_string(),
                );
            }
            ReturnDecoding::Unknown(ReturnUnknown::Word) => {
                return EvalAnswer::Declined(DeclineReason::NotExact);
            }
            ReturnDecoding::Unknown(ReturnUnknown::Options) => {
                return EvalAnswer::Declined(DeclineReason::Unsupported);
            }
            ReturnDecoding::Unknown(ReturnUnknown::Release) => {
                return EvalAnswer::Declined(unavailable(SpecSurface::TCL85_PLUS));
            }
        };
        let result = match returned.result {
            Some(at) => match input.operand(OperandId(at), FactDomain::ExactValue) {
                FactView::Exact(value, _) => ExactValueOrUnavailable::Exact(value),
                FactView::Pending => return EvalAnswer::Pending,
                FactView::Finite(..) => {
                    return EvalAnswer::Declined(DeclineReason::CorrelatedSets);
                }
                FactView::Domain(_) | FactView::Top(_) => {
                    ExactValueOrUnavailable::unproven_string()
                }
            },
            None => ExactValueOrUnavailable::exact_text(""),
        };
        let completion = match (returned.level, returned.code) {
            (0, CompletionCode::Ok) => CompletionOutcome::Normal,
            (0, CompletionCode::Error) => CompletionOutcome::Error {
                written: 0,
                message: result.clone(),
                error_code: returned.error_code.map_or_else(
                    || {
                        returned.merged_error_code.as_deref().map_or_else(
                            || ExactValueOrUnavailable::exact_text("NONE"),
                            ExactValueOrUnavailable::exact_text,
                        )
                    },
                    |at| {
                        text(at).map_or_else(ExactValueOrUnavailable::unproven_string, |code| {
                            ExactValueOrUnavailable::exact_text(code)
                        })
                    },
                ),
            },
            (level, code) => CompletionOutcome::Code {
                code,
                level,
                result: result.clone(),
            },
        };
        completed(NativeEvalId::ReturnComplete, completion, result)
    }
}

impl CommandSemantics for ReturnSemantics {
    fn identity(&self) -> &'static str {
        NativeEvalId::ReturnComplete.as_str()
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::Direct {
            id: NativeEvalId::ReturnComplete,
        }
    }

    fn evaluate(&self, input: &dyn AnalysisInputs, _budget: &mut Budget) -> EvalAnswer {
        Self::evaluate_return(input)
    }
}

/// `catch script ?resultVarName? ?optionsVarName?`: whatever the script's
/// completion, the result variable and the options variable are written.
///
/// A closed script — brace-quoted, every command with a route of its own and
/// every value exact — is run by the nested service under the protected
/// policy ([`NestedPolicy::Protected`]), which hands back the first completion
/// that is not the normal one together with the writes that ran before it.
/// The command then completes normally with the code a caller of the script
/// observes ([`CompletionOutcome::observed_code`]), and writes the result
/// variable what the script returned — its last result, the message of its
/// error, or what `return` carried — and the options variable a dictionary.
/// The writes the script made are the command's nested writes, ahead of its
/// own two stores.
///
/// The dictionary is never an exact value. `-errorinfo`, `-errorline` and
/// `-errorstack` are the interpreter's text, and from 8.6 a success may carry
/// a stale `-errorcode` (`catch {incr absent}` leaves `TCL READ VARNAME`
/// there). The store states what holds: a dictionary, and for a completion
/// other than an error the prefix `-code N -level L` (an error's dictionary
/// lists `-errorinfo` first when `error` is given one). A script that is not
/// closed, a variable that may be an array or is an element, and a third word
/// before 8.5 decline, and the existence transfer states what holds on every
/// path: both variables are bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatchSemantics;

/// `catch`.
pub static CATCH: CatchSemantics = CatchSemantics;

impl CatchSemantics {
    /// What a variable operand's store needs of its place once the script has
    /// run: a scalar or an absent place, which the store succeeds on. The
    /// script's own writes are read first, then the fact before the command;
    /// an element, which may fail on its array, a place that may be an array
    /// and one the script left unknown decline, and a fact not yet reached is
    /// pending.
    fn writable(
        input: &dyn AnalysisInputs,
        state: &EvaluationState,
        id: OperandId,
    ) -> Result<(), EvalAnswer> {
        let place = input.place(id).map_err(EvalAnswer::Declined)?;
        if place.is_element() {
            return Err(EvalAnswer::Declined(DeclineReason::Unsupported));
        }
        match written_in(&state.writes, &place.name) {
            WrittenPlace::Exact(_) => return Ok(()),
            WrittenPlace::Unknown => {
                return Err(EvalAnswer::Declined(DeclineReason::StatefulNested));
            }
            WrittenPlace::Untouched => {}
        }
        match input.prior_store(&place, FactDomain::Existence) {
            FactView::Domain(DomainFact::Existence(
                Existence::Unbound | Existence::Bound(BindingKind::Scalar),
            )) => Ok(()),
            FactView::Pending | FactView::Domain(DomainFact::Existence(Existence::Pending)) => {
                Err(EvalAnswer::Pending)
            }
            _ => Err(EvalAnswer::Declined(DeclineReason::NotExact)),
        }
    }

    /// A value stored into a variable: the exact text as a write, an unproven
    /// one as a write whose value is unavailable and whose binding is certain.
    fn stored(target: TargetId, value: ExactValueOrUnavailable) -> StoreOutcome {
        match value {
            ExactValueOrUnavailable::Exact(value) => StoreOutcome::Write { target, value },
            ExactValueOrUnavailable::Unavailable(facts) => StoreOutcome::WriteUnavailable {
                target,
                facts: FactBounds {
                    existence: Existence::Bound(BindingKind::Scalar),
                    ..facts
                },
            },
        }
    }

    /// What the options variable holds after `completion`: a dictionary, whose
    /// text starts `-code N -level L` unless the completion is an error.
    fn options(completion: &CompletionOutcome) -> FactBounds {
        let prefix = (!matches!(completion, CompletionOutcome::Error { .. })).then(|| {
            let (code, level) = completion.options_code_and_level();
            format!("-code {code} -level {level}").into_bytes()
        });
        FactBounds {
            existence: Existence::Bound(BindingKind::Scalar),
            intrep: Some(TclType::Dict),
            shape: None,
            segments: prefix.map(|prefix| SegmentFacts {
                min_len: Some(prefix.len()),
                max_len: None,
                prefix: Some(prefix),
                suffix: None,
            }),
            taint: None,
        }
    }
}

impl CommandSemantics for CatchSemantics {
    fn identity(&self) -> &'static str {
        NativeEvalId::CatchProtected.as_str()
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::Direct {
            id: NativeEvalId::CatchProtected,
        }
    }

    fn structure(&self, input: &dyn AnalysisInputs) -> PlanAnswer {
        let words = input.invocation().operands.len();
        if !(1..=3).contains(&words) {
            return PlanAnswer::Declined(DeclineReason::Unsupported);
        }
        PlanAnswer::Body {
            binders: Vec::new(),
            body: BodyPlan {
                body: OperandId(0),
                frame: FrameLevel::Relative(0),
            },
            reconcile: Reconcile::None,
            completion: CompletionProtocol::CatchAll {
                result_var: (words >= 2).then_some(TargetId(OperandId(1))),
                options_var: (words == 3).then_some(TargetId(OperandId(2))),
            },
        }
    }

    fn evaluate(&self, input: &dyn AnalysisInputs, _budget: &mut Budget) -> EvalAnswer {
        let words = input.invocation().operands.len();
        // Another count is `wrong # args`, which the route does not word.
        if !(1..=3).contains(&words) {
            return EvalAnswer::Declined(DeclineReason::Unsupported);
        }
        let target = TargetSemantics::of(input.context().profile);
        if words == 3 {
            match target.release {
                Some(release) if release >= TclVersion::V8_5 => {}
                Some(_) => return EvalAnswer::Declined(DeclineReason::Unsupported),
                None => return EvalAnswer::Declined(unavailable(SpecSurface::TCL85_PLUS)),
            }
        }
        let script = match input.body(OperandId(0)) {
            Ok(region) => region.script,
            Err(reason) => return EvalAnswer::Declined(reason),
        };
        let mut state = EvaluationState::new(NestedPolicy::Protected);
        let body = match input.nested(&script, &mut state) {
            EvalAnswer::Evaluated(body) => body,
            other => return other,
        };
        for at in 1..words {
            if let Err(answer) = Self::writable(input, &state, OperandId(at)) {
                return answer;
            }
        }
        let returned = match &body.completion {
            CompletionOutcome::Normal => body.result.clone(),
            CompletionOutcome::Code { result, .. } => result.clone(),
            CompletionOutcome::Error { message, .. } => message.clone(),
        };
        let mut ordered_stores = Vec::with_capacity(words - 1);
        if words >= 2 {
            ordered_stores.push(Self::stored(TargetId(OperandId(1)), returned));
        }
        if words == 3 {
            ordered_stores.push(StoreOutcome::WriteUnavailable {
                target: TargetId(OperandId(2)),
                facts: Self::options(&body.completion),
            });
        }
        let id = NativeEvalId::CatchProtected;
        EvalAnswer::Evaluated(Box::new(InvocationOutcome {
            completion: CompletionOutcome::Normal,
            result: ExactValueOrUnavailable::Exact(ExactValue::int(
                body.completion.observed_code(),
            )),
            nested_writes: state.writes,
            ordered_stores,
            types: TypeFacts {
                result: Some(TclType::Int),
                ..TypeFacts::default()
            },
            evidence: DependencyEvidence {
                route: Some(RouteIdentity {
                    route: EvalRoute::Direct { id },
                    implementation: id.as_str(),
                    revision: REVISION,
                }),
                numerals: target.numerals,
                characters: target.character_model,
                release: target.release,
                ..state.evidence
            },
        }))
    }

    fn transfer(
        &self,
        domain: FactDomain,
        input: &dyn AnalysisInputs,
        _budget: &mut Budget,
    ) -> TransferAnswer {
        if domain != FactDomain::Existence {
            return TransferAnswer::Generic;
        }
        let outcomes: Vec<_> = input
            .invocation()
            .operands_with_role(ArgRole::VarWrite)
            .filter(|id| input.place(*id).is_ok())
            .map(|id| (TargetId(id), ExistenceOutcome::Bind(BindingKind::Scalar)))
            .collect();
        if outcomes.is_empty() {
            return TransferAnswer::Generic;
        }
        TransferAnswer::Existence(ExistenceTransfer {
            paths: vec![CompletionPath {
                completion: CompletionCodeDomain::Any,
                outcomes,
            }],
        })
    }
}
/// `try body ?handler…? ?finally script?`: the protected body, the handlers in
/// the order they are tried, and the `finally` script that runs on every path.
///
/// The structure is read from the command's clause grammar: the plan is a body
/// run in the frame the command is written in, whose completion
/// ([`CompletionProtocol::Handlers`]) runs the first handler that selects it,
/// each [`HandlerPlan`] carrying how its pattern selects (`on` by code, `trap`
/// by `-errorcode` prefix), the pattern's operand, the names its variable list
/// binds and its script — `None` for a `-` handler, which runs the next
/// script. The binders are the first two elements of the list, the result
/// variable then the options variable (a third is ignored, as `try` ignores
/// it); an empty element binds nothing and is kept as an empty name, so that
/// the position says which is which. What a plan cannot place declines: a
/// keyword or `-` that is computed, a variable list the analysis does not know
/// exactly, a word that expands into several, and a shape `try` rejects (a
/// last handler whose script is `-`, a `finally` that is not last). The
/// handlers' own facts are [`HandlerChain`]'s.
///
/// There is no evaluation route: the command's value is its body's or a
/// handler's, and nothing here runs them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrySemantics {
    /// The command's clause grammar, which says where each clause stands.
    pub grammar: &'static ClauseGrammarSpec,
}

impl TrySemantics {
    /// The binders a handler's variable-list word names: its first two
    /// elements, in order.
    fn binders(input: &dyn AnalysisInputs, list: OperandId) -> Result<Vec<Binder>, DeclineReason> {
        let text = match input.operand(list, FactDomain::ExactValue) {
            FactView::Exact(value, _) => {
                String::from_utf8(value.bytes).map_err(|_| DeclineReason::NotText)?
            }
            FactView::Top(reason) => return Err(reason),
            FactView::Pending | FactView::Finite(..) | FactView::Domain(_) => {
                return Err(DeclineReason::NotExact);
            }
        };
        // A malformed list is the command's error.
        let names = input
            .context()
            .read_list(&text)
            .map_err(|_| DeclineReason::WrongRepresentation)?;
        Ok(names
            .iter()
            .take(2)
            .map(|name| Binder {
                name: BinderName::Declared((*name).to_string()),
                kind: BindingKind::Scalar,
            })
            .collect())
    }

    /// The plan of the handler clause `at` of `plan`.
    fn handler(
        input: &dyn AnalysisInputs,
        plan: &ClausePlan,
        at: usize,
    ) -> Result<HandlerPlan, DeclineReason> {
        let clause = &plan.clauses[at];
        let (pattern, matches) = clause.handler().ok_or(DeclineReason::Unsupported)?;
        let list = clause
            .operand(ArgRole::LoopVarList)
            .ok_or(DeclineReason::Unsupported)?;
        let body = if plan.falls_through(at) {
            None
        } else {
            Some(OperandId(
                clause
                    .operand(ArgRole::Body)
                    .ok_or(DeclineReason::Unsupported)?,
            ))
        };
        Ok(HandlerPlan {
            matches,
            pattern: OperandId(pattern),
            binders: Self::binders(input, OperandId(list))?,
            body,
        })
    }
}

impl CommandSemantics for TrySemantics {
    fn identity(&self) -> &'static str {
        "body:try"
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::None {
            reason: NoRouteReason::Unauthored,
        }
    }

    fn structure(&self, input: &dyn AnalysisInputs) -> PlanAnswer {
        let view = input.invocation();
        let first = view.argument_offset;
        let words = view.operands.get(first..).unwrap_or_default();
        // A word that expands, or a region with no words, leaves the count of
        // clauses unknown.
        if words.iter().any(|word| {
            matches!(
                word.kind,
                InvocationWordKind::Expanded | InvocationWordKind::Opaque
            )
        }) {
            return PlanAnswer::Declined(DeclineReason::Unsupported);
        }
        let texts: Vec<&str> = words.iter().map(|word| word.text).collect();
        let computed: Vec<bool> = words
            .iter()
            .map(|word| word.kind != InvocationWordKind::Literal)
            .collect();
        // Tcl decides a computed keyword, or a computed `-`, by its value.
        let Ok(plan) = self
            .grammar
            .walk_words_or_abstain(&texts, &computed, &[], None)
        else {
            return PlanAnswer::Declined(DeclineReason::NotExact);
        };
        if plan.defect.is_some() {
            return PlanAnswer::Declined(DeclineReason::WrongRepresentation);
        }
        let plan = plan.offset_by(first);
        let mut body = None;
        let mut handlers = Vec::new();
        let mut finally = None;
        for (at, clause) in plan.clauses.iter().enumerate() {
            match clause.row {
                ClauseRowId::Head => body = clause.operand(ArgRole::Body).map(OperandId),
                ClauseRowId::Tail => finally = clause.operand(ArgRole::Body).map(OperandId),
                ClauseRowId::Row(_) => match Self::handler(input, &plan, at) {
                    Ok(handler) => handlers.push(handler),
                    Err(reason) => return PlanAnswer::Declined(reason),
                },
            }
        }
        let Some(body) = body else {
            return PlanAnswer::Declined(DeclineReason::WrongRepresentation);
        };
        // `try` rejects a chain whose last handler runs the script after it.
        if handlers
            .last()
            .is_some_and(|handler| handler.body.is_none())
        {
            return PlanAnswer::Declined(DeclineReason::WrongRepresentation);
        }
        PlanAnswer::Body {
            binders: Vec::new(),
            body: BodyPlan {
                body,
                frame: FrameLevel::Relative(0),
            },
            reconcile: Reconcile::None,
            completion: CompletionProtocol::Handlers { handlers, finally },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn return_value_transfer_keeps_actual_numeric_context_and_merged_error_code() {
        // naming.completion.return-option-pair-grammar
        // docs/design/analysis/name-resolution-proofs/completion-return-option-pair-grammar.md
        // Software overlay/route contract. A retained mixed numeral grammar is
        // not a newly measured C90 engine or a Native object/handler receipt.
        let profile = tcl_registry::model::ingress::resolve_known_environment("tcl9.0")
            .expect("a known environment")
            .unit_profile();
        let mut context = tcl_registry::value_transfer::AnalysisContext::detached(Some(profile));
        context.grammar.numbers = tcl_syntax::number::NumberSyntax::Tcl85;
        let inputs = tcl_registry::value_transfer::LiteralInputs::new(
            "return",
            None,
            &["-code", "010", "RESULT"],
            Some(profile),
        )
        .with_context(context);
        let EvalAnswer::Evaluated(outcome) = RETURN.evaluate(&inputs, &mut Budget::evaluation())
        else {
            panic!("exact source value route");
        };
        assert_eq!(outcome.completion.options_code_and_level(), (8, 1));
        let inputs = tcl_registry::value_transfer::LiteralInputs::new(
            "return",
            None,
            &[
                "-options",
                "-code error -level 0 -errorcode {MERGED CODE}",
                "RESULT",
            ],
            Some(profile),
        );
        let EvalAnswer::Evaluated(outcome) = RETURN.evaluate(&inputs, &mut Budget::evaluation())
        else {
            panic!("exact dictionary route");
        };
        let CompletionOutcome::Error { error_code, .. } = outcome.completion else {
            panic!("selected level-zero error");
        };
        assert_eq!(
            error_code,
            ExactValueOrUnavailable::exact_text("MERGED CODE")
        );
    }
}

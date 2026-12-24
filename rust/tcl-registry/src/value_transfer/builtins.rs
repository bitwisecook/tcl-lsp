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

//! The shipped value-position specialisations.
//!
//! Each declaration names its route — a catalogued direct evaluator or the
//! shared expression engine — and its result type. Every direct evaluator
//! ([`STRING_RANGE`], [`LIST_OF_ARGS`], [`LIST_LENGTH`], [`STRING_LENGTH`],
//! [`SPLIT`], [`STRING_FIRST`], [`STRING_MATCH`], [`FORMAT_TEMPLATE`],
//! [`BINARY_FORMAT`]) is registry-owned: a call into the shared core over
//! [`ConstOps`]. The expression route ([`EXPR`]) assembles its arguments
//! here ([`ExpressionRoute::assemble`]) and is evaluated by the driver's
//! engine adapter, which feeds the shared engine the analysis services.

use tcl_syntax::value::ValueOps;

use crate::arg_role::ArgRole;
use crate::frame_effect::FrameLevel;
use crate::types::TclType;

use super::CommandSemantics;
use super::answers::{
    Binder, BinderName, BindingKind, BodyPlan, CompletionOutcome, CompletionPath,
    CompletionProtocol, DependencyEvidence, EvalAnswer, ExactValue, ExactValueOrUnavailable,
    ExistenceOutcome, ExistenceTransfer, ExitRule, InvocationOutcome, IterableKind, IterationPlan,
    PlanAnswer, RepresentationEvidence, RouteIdentity, TransferAnswer, TypeFacts,
};
use super::const_ops::{ConstOps, ConstValue, Needs, Representation, TargetSemantics};
use super::context::Budget;
use super::decline::{Axis, DeclineReason, NoRouteReason};
use super::inputs::{AnalysisInputs, FactDomain, InvocationLayout, OperandId, TargetId, WordPart};
use super::publication::{Publication, open_words, ordered_writes_transfer, stopped};
use super::route::{EvalRoute, LanguageProfileId, NativeEvalId};

/// The revision of the registry-owned `string range` evaluator.
const STRING_RANGE_REVISION: u64 = 1;

/// A class test writes its failure index only on failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StringIsSemantics;

/// `string is class ?-strict? -failindex var string`.
pub static STRING_IS: StringIsSemantics = StringIsSemantics;

impl StringIsSemantics {
    const NEEDS: Needs = Needs::STRING_CLASSES.union(Needs::SOURCE_ENCODING);

    fn membership<'b>(
        input: &dyn AnalysisInputs,
        budget: &'b mut Budget,
    ) -> Result<(ConstOps<'b>, Option<OperandId>, bool), EvalAnswer> {
        use crate::commands::tcl::{fold_is, fold_is_member, string_is_options};
        use tcl_cmd_core::string_is::resolve_class;

        let decline = || EvalAnswer::Declined(DeclineReason::Unsupported);
        let (mut ops, words, targets) = open_words(input, budget, Self::NEEDS)?;
        let offset = input.invocation().argument_offset;
        let args: Vec<_> = words
            .get(offset..)
            .ok_or_else(decline)?
            .iter()
            .map(String::as_str)
            .collect();
        let (strict, target) = string_is_options(&args).ok_or_else(decline)?;
        let value = args.last().ok_or_else(decline)?;
        ops.charge(u64::try_from(value.len()).unwrap_or(u64::MAX))
            .map_err(EvalAnswer::Declined)?;
        let profile = input.context().profile;
        let release = profile.and_then(tcl_dialect::DialectProfile::evaluation_point);
        let Some(target) = target else {
            if !targets.is_empty() {
                return Err(decline());
            }
            let result = fold_is(&args, release).ok_or_else(decline)?;
            return Ok((ops, None, result == "1"));
        };
        let target = OperandId(offset + target);
        if targets.as_slice() != [target]
            || !profile.is_some_and(tcl_dialect::DialectProfile::is_tcl_release)
        {
            return Err(decline());
        }
        let release = release.ok_or_else(decline)?;
        let class = resolve_class(args[0], release).map_err(|_| decline())?;
        let result = fold_is_member(class, value, strict, Some(release)).ok_or_else(decline)?;
        Ok((ops, Some(target), result == "1"))
    }
}

impl CommandSemantics for StringIsSemantics {
    fn identity(&self) -> &'static str {
        NativeEvalId::StringIsMembership.as_str()
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::Direct {
            id: NativeEvalId::StringIsMembership,
        }
    }

    fn evaluate(&self, input: &dyn AnalysisInputs, budget: &mut Budget) -> EvalAnswer {
        let (ops, target, member) = match Self::membership(input, budget) {
            // The failure path proves the target is bound, but its exact
            // index depends on the class's parser.
            Ok((_, Some(_), false)) => return EvalAnswer::Declined(DeclineReason::Unsupported),
            Ok(answer) => answer,
            Err(answer) => return answer,
        };
        Publication::preserving(
            ConstValue::int(i64::from(member)),
            TclType::Boolean,
            target.as_slice(),
        )
        .publish(ops, None, NativeEvalId::StringIsMembership, 1)
    }

    fn transfer(
        &self,
        domain: FactDomain,
        input: &dyn AnalysisInputs,
        budget: &mut Budget,
    ) -> TransferAnswer {
        if domain == FactDomain::Existence
            && matches!(Self::membership(input, budget), Ok((_, Some(_), false)))
        {
            ordered_writes_transfer(input)
        } else {
            TransferAnswer::Generic
        }
    }
}

/// The revision of the registry-owned list and length evaluators: 1 is the
/// shared cores over `ConstOps`.
const LIST_AND_LENGTH_REVISION: u64 = 1;

/// The revision of the registry-owned `split` and `string match` evaluators.
const SEARCH_REVISION: u64 = 1;
/// The revision of the registry-owned `string first` evaluator.
const STRING_FIRST_REVISION: u64 = 2;

/// Operand `index`'s exact value, or the answer that stands in for one that
/// is not ([`super::inputs::FactView::exact`]).
fn exact_operand(input: &dyn AnalysisInputs, index: usize) -> Result<ExactValue, EvalAnswer> {
    input
        .operand(OperandId(index), FactDomain::ExactValue)
        .exact()
}

/// Operands `range`'s exact values, in order.
pub(super) fn exact_operands(
    input: &dyn AnalysisInputs,
    range: std::ops::Range<usize>,
) -> Result<Vec<ConstValue>, EvalAnswer> {
    range
        .map(|index| exact_operand(input, index).map(|value| ConstValue::from_exact(&value)))
        .collect()
}

/// The outcome of a pure direct route: its result, no store, and the
/// evidence it rests on.
pub(super) fn pure_outcome(
    id: NativeEvalId,
    revision: u64,
    value: ExactValue,
    result_type: TclType,
    evidence: DependencyEvidence,
) -> EvalAnswer {
    EvalAnswer::Evaluated(Box::new(InvocationOutcome {
        completion: CompletionOutcome::Normal,
        nested_writes: Vec::new(),
        result: ExactValueOrUnavailable::Exact(value),
        ordered_stores: Vec::new(),
        types: TypeFacts {
            result: Some(result_type),
            per_target: Vec::new(),
            shapes: Vec::new(),
        },
        evidence: DependencyEvidence {
            route: Some(RouteIdentity {
                route: EvalRoute::Direct { id },
                implementation: id.as_str(),
                revision,
            }),
            ..evidence
        },
    }))
}

/// Run `compute` over a value model admitted for `needs`: the exact value
/// it returns, or the first recorded fault.
fn run_core_declining(
    input: &dyn AnalysisInputs,
    budget: &mut Budget,
    needs: Needs,
    compute: impl FnOnce(&mut ConstOps<'_>) -> Result<ConstValue, DeclineReason>,
) -> Result<(ExactValue, TargetSemantics), DeclineReason> {
    let mut ops = ConstOps::admit(input.context(), budget, needs)?;
    let target = *ops.target();
    let value = compute(&mut ops)?;
    ops.take(value).map(|value| (value, target))
}

/// [`run_core_declining`] for a route on `id` at `revision` that models its
/// core's error as the completion it is: the error the program raises
/// ([`ConstOps::raised`]) is the answer, and every other failure a decline.
fn run_core(
    input: &dyn AnalysisInputs,
    budget: &mut Budget,
    (id, revision): (NativeEvalId, u64),
    needs: Needs,
    compute: impl FnOnce(&mut ConstOps<'_>) -> Result<ConstValue, DeclineReason>,
) -> Result<(ExactValue, TargetSemantics), EvalAnswer> {
    let mut ops = ConstOps::admit(input.context(), budget, needs).map_err(EvalAnswer::Declined)?;
    let target = *ops.target();
    let value = match compute(&mut ops) {
        Ok(value) => value,
        Err(reason) => return Err(stopped(&mut ops, reason, id, revision)),
    };
    ops.take(value)
        .map(|value| (value, target))
        .map_err(EvalAnswer::Declined)
}

/// The type transfer of a route that writes nothing: its result type.
pub(super) fn result_type_transfer(domain: FactDomain, result_type: TclType) -> TransferAnswer {
    match domain {
        FactDomain::Type => TransferAnswer::Type(TypeFacts {
            result: Some(result_type),
            per_target: Vec::new(),
            shapes: Vec::new(),
        }),
        _ => TransferAnswer::Generic,
    }
}

/// `string range string first last` on the direct route: the shared string
/// core over [`ConstOps`], with the index numerals pre-resolved under the
/// admitted grammar so the release-less target declines where the releases
/// disagree (`string range abcdefghijkl 010 end` is `ijkl` up to 8.6 and
/// `kl` from 9.0) and a
/// non-ASCII operand admitted only where the target decodes source as
/// UTF-8.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StringRangeSemantics;

/// `string range string first last`.
pub static STRING_RANGE: StringRangeSemantics = StringRangeSemantics;

impl StringRangeSemantics {
    /// The axes the core reads.
    pub const NEEDS: Needs = Needs::INDEX_GRAMMAR
        .union(Needs::CHAR_INDEXING)
        .union(Needs::SOURCE_ENCODING);

    fn evaluate_range(input: &dyn AnalysisInputs, budget: &mut Budget) -> EvalAnswer {
        // Operand 0 is the subcommand word.
        if input.invocation().operands.len() != 4 {
            return EvalAnswer::Declined(DeclineReason::Unsupported);
        }
        let exact = match exact_operands(input, 1..4) {
            Ok(exact) => exact,
            Err(answer) => return answer,
        };
        let [subject, first, last] = exact.as_slice() else {
            return EvalAnswer::Declined(DeclineReason::Unsupported);
        };
        let mut ops = match ConstOps::admit(input.context(), budget, Self::NEEDS) {
            Ok(ops) => ops,
            Err(reason) => return EvalAnswer::Declined(reason),
        };
        let target = *ops.target();
        let computed = ops.admissible_text(subject).and_then(|text| {
            if target
                .release
                .is_none_or(|release| release < tcl_dialect::TclVersion::V9_0)
                && text.chars().any(|c| c.len_utf16() == 2)
            {
                return Err(DeclineReason::ReleaseAmbiguous(Axis::CharIndexing));
            }
            let len = text.chars().count();
            let first = ops.index(first, len)?;
            let last = ops.index(last, len)?;
            let numbers = ops.index_numbers();
            tcl_cmd_core::string::range(&mut ops, subject, &first, &last, numbers)
                .map_err(|error| ops.decline(&error))
        });
        let value = match computed {
            Ok(value) => match ops.take(value) {
                Ok(value) => value,
                Err(reason) => return EvalAnswer::Declined(reason),
            },
            Err(reason) => {
                return stopped(
                    &mut ops,
                    reason,
                    NativeEvalId::StringRange,
                    STRING_RANGE_REVISION,
                );
            }
        };
        EvalAnswer::Evaluated(Box::new(InvocationOutcome {
            completion: CompletionOutcome::Normal,
            nested_writes: Vec::new(),
            result: ExactValueOrUnavailable::Exact(value),
            ordered_stores: Vec::new(),
            types: TypeFacts {
                result: Some(TclType::String),
                per_target: Vec::new(),
                shapes: Vec::new(),
            },
            evidence: DependencyEvidence {
                route: Some(RouteIdentity {
                    route: EvalRoute::Direct {
                        id: NativeEvalId::StringRange,
                    },
                    implementation: NativeEvalId::StringRange.as_str(),
                    revision: STRING_RANGE_REVISION,
                }),
                numerals: target.numerals,
                release: target.release,
                ..DependencyEvidence::default()
            },
        }))
    }
}

impl CommandSemantics for StringRangeSemantics {
    fn identity(&self) -> &'static str {
        NativeEvalId::StringRange.as_str()
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::Direct {
            id: NativeEvalId::StringRange,
        }
    }

    fn transfer(
        &self,
        domain: FactDomain,
        _input: &dyn AnalysisInputs,
        _budget: &mut Budget,
    ) -> TransferAnswer {
        match domain {
            FactDomain::Type => TransferAnswer::Type(TypeFacts {
                result: Some(TclType::String),
                per_target: Vec::new(),
                shapes: Vec::new(),
            }),
            _ => TransferAnswer::Generic,
        }
    }

    fn evaluate(&self, input: &dyn AnalysisInputs, budget: &mut Budget) -> EvalAnswer {
        Self::evaluate_range(input, budget)
    }
}

/// The bounded `string repeat` value used by diagnostics and source rewrites.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StringRepeatSemantics;

/// `string repeat string count`.
pub static STRING_REPEAT: StringRepeatSemantics = StringRepeatSemantics;

impl StringRepeatSemantics {
    const NEEDS: Needs = Needs::NUMERAL_GRAMMAR.union(Needs::SOURCE_ENCODING);
    const REVISION: u64 = 1;

    fn repeat(
        ops: &mut ConstOps<'_>,
        subject: &ConstValue,
        count: &ConstValue,
    ) -> Result<ConstValue, DeclineReason> {
        // Tcl 9 can repeat a byte array as bytes, while earlier releases
        // build a string from its text representation.
        if subject.repr == Representation::ByteArray {
            return Err(DeclineReason::Unsupported);
        }
        let text = ops.admissible_text(subject)?;
        let spelling = ops.text_of(count)?;
        // Source rewrites also run on Tcl releases with a different numeral
        // grammar. The count and result must fit Tcl 8.x's C int bounds.
        let count = tcl_syntax::number::Numbers::Unknown
            .parse_wide(&spelling)
            .filter(|count| (i64::from(i32::MIN)..=10_000).contains(count))
            .ok_or(DeclineReason::Unsupported)?;
        let copies = usize::try_from(count.max(0)).map_err(|_| DeclineReason::Unsupported)?;
        let bytes = text
            .len()
            .checked_mul(copies)
            .filter(|&bytes| bytes <= 1 << 20)
            .ok_or(DeclineReason::Unsupported)?;
        ops.charge(u64::try_from(copies).unwrap_or(u64::MAX))?;
        ops.charge_bytes(u64::try_from(bytes).unwrap_or(u64::MAX))?;
        tcl_cmd_core::string::repeat_count(ops, subject, count).map_err(|error| ops.decline(&error))
    }
}

impl CommandSemantics for StringRepeatSemantics {
    fn identity(&self) -> &'static str {
        NativeEvalId::StringRepeat.as_str()
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::Direct {
            id: NativeEvalId::StringRepeat,
        }
    }

    fn evaluate(&self, input: &dyn AnalysisInputs, budget: &mut Budget) -> EvalAnswer {
        let view = input.invocation();
        let args = match exact_operands(input, view.argument_offset..view.operands.len()) {
            Ok(args) => args,
            Err(answer) => return answer,
        };
        let [subject, count] = args.as_slice() else {
            return EvalAnswer::Declined(DeclineReason::Unsupported);
        };
        let id = NativeEvalId::StringRepeat;
        match run_core(input, budget, (id, Self::REVISION), Self::NEEDS, |ops| {
            Self::repeat(ops, subject, count)
        }) {
            Ok((value, target)) => {
                let result_type = match value.representation {
                    RepresentationEvidence::Constructed(repr) => repr,
                    RepresentationEvidence::Unknown => TclType::String,
                };
                pure_outcome(
                    id,
                    Self::REVISION,
                    value,
                    result_type,
                    DependencyEvidence {
                        release: target.release,
                        ..DependencyEvidence::default()
                    },
                )
            }
            Err(answer) => answer,
        }
    }
}

/// `list ?arg …?` on the direct route: the list core over [`ConstOps`],
/// the arguments rendered as one canonical list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListOfArgsSemantics;

/// `list ?arg …?`.
pub static LIST_OF_ARGS: ListOfArgsSemantics = ListOfArgsSemantics;

impl ListOfArgsSemantics {
    /// The axis the core reads: how a list result is quoted.
    pub const NEEDS: Needs = Needs::LIST_RENDERING;
}

impl CommandSemantics for ListOfArgsSemantics {
    fn identity(&self) -> &'static str {
        NativeEvalId::ListOfArgs.as_str()
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::Direct {
            id: NativeEvalId::ListOfArgs,
        }
    }

    fn transfer(
        &self,
        domain: FactDomain,
        _input: &dyn AnalysisInputs,
        _budget: &mut Budget,
    ) -> TransferAnswer {
        result_type_transfer(domain, TclType::List)
    }

    fn evaluate(&self, input: &dyn AnalysisInputs, budget: &mut Budget) -> EvalAnswer {
        let view = input.invocation();
        let args = match exact_operands(input, view.argument_offset..view.operands.len()) {
            Ok(args) => args,
            Err(answer) => return answer,
        };
        match run_core(
            input,
            budget,
            (NativeEvalId::ListOfArgs, LIST_AND_LENGTH_REVISION),
            Self::NEEDS,
            |ops| Ok(tcl_cmd_core::list::list(ops, &args)),
        ) {
            Ok((value, target)) => pure_outcome(
                NativeEvalId::ListOfArgs,
                LIST_AND_LENGTH_REVISION,
                value,
                TclType::List,
                DependencyEvidence {
                    release: target.release,
                    ..DependencyEvidence::default()
                },
            ),
            Err(answer) => answer,
        }
    }
}

/// `llength list` on the direct route: the list core's element count over
/// the list parse, charged per element. A value that is not a list is the
/// program's error, never a count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListLengthSemantics;

/// `llength list`.
pub static LIST_LENGTH: ListLengthSemantics = ListLengthSemantics;

impl ListLengthSemantics {
    /// No axis: counting a list's elements reads nothing release-dependent.
    pub const NEEDS: Needs = Needs::NONE;
}

impl CommandSemantics for ListLengthSemantics {
    fn identity(&self) -> &'static str {
        NativeEvalId::ListLength.as_str()
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::Direct {
            id: NativeEvalId::ListLength,
        }
    }

    fn transfer(
        &self,
        domain: FactDomain,
        _input: &dyn AnalysisInputs,
        _budget: &mut Budget,
    ) -> TransferAnswer {
        result_type_transfer(domain, TclType::Int)
    }

    fn evaluate(&self, input: &dyn AnalysisInputs, budget: &mut Budget) -> EvalAnswer {
        let first = input.invocation().argument_offset;
        if input.invocation().operands.len() != first + 1 {
            return EvalAnswer::Declined(DeclineReason::Unsupported);
        }
        let list = match exact_operands(input, first..first + 1) {
            Ok(mut args) => args.remove(0),
            Err(answer) => return answer,
        };
        match run_core(
            input,
            budget,
            (NativeEvalId::ListLength, LIST_AND_LENGTH_REVISION),
            Self::NEEDS,
            |ops| tcl_cmd_core::list::llength(ops, &list).map_err(|error| ops.decline(&error)),
        ) {
            Ok((value, target)) => pure_outcome(
                NativeEvalId::ListLength,
                LIST_AND_LENGTH_REVISION,
                value,
                TclType::Int,
                DependencyEvidence {
                    release: target.release,
                    ..DependencyEvidence::default()
                },
            ),
            Err(answer) => answer,
        }
    }
}

/// `string length string` on the direct route: the string core's character
/// count under the target's character model, with a non-ASCII operand
/// admitted only where the target decodes source as UTF-8 (`string length
/// héllo` from a UTF-8 file is 6 up to 8.6 and 5 from 9.0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StringLengthSemantics;

/// `string length string`.
pub static STRING_LENGTH: StringLengthSemantics = StringLengthSemantics;

impl StringLengthSemantics {
    /// The axes the core reads.
    pub const NEEDS: Needs = Needs::CHAR_MODEL.union(Needs::SOURCE_ENCODING);
}

impl CommandSemantics for StringLengthSemantics {
    fn identity(&self) -> &'static str {
        NativeEvalId::StringLength.as_str()
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::Direct {
            id: NativeEvalId::StringLength,
        }
    }

    fn transfer(
        &self,
        domain: FactDomain,
        _input: &dyn AnalysisInputs,
        _budget: &mut Budget,
    ) -> TransferAnswer {
        result_type_transfer(domain, TclType::Int)
    }

    fn evaluate(&self, input: &dyn AnalysisInputs, budget: &mut Budget) -> EvalAnswer {
        // Operand 0 is the subcommand word.
        if input.invocation().operands.len() != 2 {
            return EvalAnswer::Declined(DeclineReason::Unsupported);
        }
        let subject = match exact_operands(input, 1..2) {
            Ok(mut args) => args.remove(0),
            Err(answer) => return answer,
        };
        match run_core(
            input,
            budget,
            (NativeEvalId::StringLength, LIST_AND_LENGTH_REVISION),
            Self::NEEDS,
            |ops| {
                ops.admissible_text(&subject)?;
                Ok(tcl_cmd_core::string::length(ops, &subject))
            },
        ) {
            Ok((value, target)) => pure_outcome(
                NativeEvalId::StringLength,
                LIST_AND_LENGTH_REVISION,
                value,
                TclType::Int,
                DependencyEvidence {
                    characters: target.character_model,
                    release: target.release,
                    ..DependencyEvidence::default()
                },
            ),
            Err(answer) => answer,
        }
    }
}

/// `lrange list first last` over the shared list core and the admitted index
/// grammar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListRangeSemantics;

/// `lrange list first last`.
pub static LIST_RANGE: ListRangeSemantics = ListRangeSemantics;

impl ListRangeSemantics {
    const NEEDS: Needs = Needs::LIST_RENDERING
        .union(Needs::INDEX_GRAMMAR)
        .union(Needs::SOURCE_ENCODING);
    const REVISION: u64 = 1;
}

impl CommandSemantics for ListRangeSemantics {
    fn identity(&self) -> &'static str {
        NativeEvalId::ListRange.as_str()
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::Direct {
            id: NativeEvalId::ListRange,
        }
    }

    fn transfer(
        &self,
        domain: FactDomain,
        _input: &dyn AnalysisInputs,
        _budget: &mut Budget,
    ) -> TransferAnswer {
        result_type_transfer(domain, TclType::List)
    }

    fn evaluate(&self, input: &dyn AnalysisInputs, budget: &mut Budget) -> EvalAnswer {
        let start = input.invocation().argument_offset;
        let end = input.invocation().operands.len();
        if end.saturating_sub(start) != 3 {
            return EvalAnswer::Declined(DeclineReason::Unsupported);
        }
        let args = match exact_operands(input, start..end) {
            Ok(args) => args,
            Err(answer) => return answer,
        };
        let [container, first, last] = args.as_slice() else {
            return EvalAnswer::Declined(DeclineReason::Unsupported);
        };
        let id = NativeEvalId::ListRange;
        match run_core(input, budget, (id, Self::REVISION), Self::NEEDS, |ops| {
            for arg in &args {
                ops.admissible_text(arg)?;
            }
            let elems = ops
                .list_elements(container)
                .map_err(|error| ops.decline_value(&error))?;
            let first = ops.resolved_index(first, elems.len())?;
            let last = ops.resolved_index(last, elems.len())?;
            Ok(tcl_cmd_core::list::lrange_from_elements(
                ops, &elems, first, last,
            ))
        }) {
            Ok((value, target)) => pure_outcome(
                id,
                Self::REVISION,
                value,
                TclType::List,
                DependencyEvidence {
                    release: target.release,
                    ..DependencyEvidence::default()
                },
            ),
            Err(answer) => answer,
        }
    }
}

/// `lreverse list` over the shared list core.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListReverseSemantics;

/// `lreverse list`.
pub static LIST_REVERSE: ListReverseSemantics = ListReverseSemantics;

impl ListReverseSemantics {
    const NEEDS: Needs = Needs::LIST_RENDERING.union(Needs::SOURCE_ENCODING);
    const REVISION: u64 = 1;
}

impl CommandSemantics for ListReverseSemantics {
    fn identity(&self) -> &'static str {
        NativeEvalId::ListReverse.as_str()
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::Direct {
            id: NativeEvalId::ListReverse,
        }
    }

    fn transfer(
        &self,
        domain: FactDomain,
        _input: &dyn AnalysisInputs,
        _budget: &mut Budget,
    ) -> TransferAnswer {
        result_type_transfer(domain, TclType::List)
    }

    fn evaluate(&self, input: &dyn AnalysisInputs, budget: &mut Budget) -> EvalAnswer {
        let first = input.invocation().argument_offset;
        if input.invocation().operands.len() != first + 1 {
            return EvalAnswer::Declined(DeclineReason::Unsupported);
        }
        let list = match exact_operands(input, first..first + 1) {
            Ok(mut args) => args.remove(0),
            Err(answer) => return answer,
        };
        let id = NativeEvalId::ListReverse;
        match run_core(input, budget, (id, Self::REVISION), Self::NEEDS, |ops| {
            ops.admissible_text(&list)?;
            tcl_cmd_core::list::lreverse(ops, &list).map_err(|error| ops.decline(&error))
        }) {
            Ok((value, target)) => pure_outcome(
                id,
                Self::REVISION,
                value,
                TclType::List,
                DependencyEvidence {
                    release: target.release,
                    ..DependencyEvidence::default()
                },
            ),
            Err(answer) => answer,
        }
    }
}

/// `lrepeat count ?element ...?` over the shared list core. 8.5 raises on a
/// count below 1 and on no element, where 8.6 on returns the empty list, so
/// those answer only under a release from 8.6; a negative count, whose error
/// each release words apart, declines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListRepeatSemantics;

/// `lrepeat count ?element ...?`.
pub static LIST_REPEAT: ListRepeatSemantics = ListRepeatSemantics;

impl ListRepeatSemantics {
    const NEEDS: Needs = Needs::LIST_RENDERING
        .union(Needs::NUMERAL_GRAMMAR)
        .union(Needs::SOURCE_ENCODING);
    const REVISION: u64 = 1;
}

impl CommandSemantics for ListRepeatSemantics {
    fn identity(&self) -> &'static str {
        NativeEvalId::ListRepeat.as_str()
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::Direct {
            id: NativeEvalId::ListRepeat,
        }
    }

    fn transfer(
        &self,
        domain: FactDomain,
        _input: &dyn AnalysisInputs,
        _budget: &mut Budget,
    ) -> TransferAnswer {
        result_type_transfer(domain, TclType::List)
    }

    fn evaluate(&self, input: &dyn AnalysisInputs, budget: &mut Budget) -> EvalAnswer {
        let view = input.invocation();
        if view.operands.len() <= view.argument_offset {
            return EvalAnswer::Declined(DeclineReason::Unsupported);
        }
        let args = match exact_operands(input, view.argument_offset..view.operands.len()) {
            Ok(args) => args,
            Err(answer) => return answer,
        };
        let Some((count, values)) = args.split_first() else {
            return EvalAnswer::Declined(DeclineReason::Unsupported);
        };
        let id = NativeEvalId::ListRepeat;
        match run_core(input, budget, (id, Self::REVISION), Self::NEEDS, |ops| {
            for arg in &args {
                ops.admissible_text(arg)?;
            }
            let n = ops
                .as_int(count)
                .map_err(|error| ops.decline_value(&error))?;
            // An unknown release may be the strictest that has the command.
            let release = ops
                .target()
                .release
                .unwrap_or(tcl_dialect::TclVersion::V8_5);
            let from_8_6 = release >= tcl_dialect::TclVersion::V8_6;
            // Before 9.0 the count is a C `int`: 2147483648 wraps to a bad
            // count and 4294967296 is too large to represent.
            let wide_count = release >= tcl_dialect::TclVersion::V9_0;
            if n < 0
                || ((n == 0 || values.is_empty()) && !from_8_6)
                || (n > i64::from(i32::MAX) && !wide_count)
            {
                return Err(DeclineReason::Unsupported);
            }
            // Charged before the core builds anything: it measures only under
            // an embedder's value-size limit, which `ConstOps` does not set.
            let times = u64::try_from(n).unwrap_or(u64::MAX);
            let width = |len: usize| u64::try_from(len).unwrap_or(u64::MAX);
            let once = values
                .iter()
                .map(|value| width(ops.as_str(value).len()).saturating_add(1))
                .fold(0u64, u64::saturating_add);
            ops.charge(times.saturating_mul(width(values.len())))?;
            ops.charge_bytes(times.saturating_mul(once))?;
            tcl_cmd_core::list::lrepeat(ops, count, values, release)
                .map_err(|error| ops.decline(&error))
        }) {
            Ok((value, target)) => pure_outcome(
                id,
                Self::REVISION,
                value,
                TclType::List,
                DependencyEvidence {
                    release: target.release,
                    ..DependencyEvidence::default()
                },
            ),
            Err(answer) => answer,
        }
    }
}

/// `concat ?arg ...?` over the shared list core: each argument trimmed, the
/// empty ones dropped, the rest joined by single spaces. Where 8.5 may join
/// the words as lists, and so render differently, it declines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConcatSemantics;

/// `concat ?arg ...?`.
pub static CONCAT: ConcatSemantics = ConcatSemantics;

impl ConcatSemantics {
    const NEEDS: Needs = Needs::SOURCE_ENCODING;
    const REVISION: u64 = 1;
}

impl CommandSemantics for ConcatSemantics {
    fn identity(&self) -> &'static str {
        NativeEvalId::Concat.as_str()
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::Direct {
            id: NativeEvalId::Concat,
        }
    }

    fn transfer(
        &self,
        domain: FactDomain,
        _input: &dyn AnalysisInputs,
        _budget: &mut Budget,
    ) -> TransferAnswer {
        result_type_transfer(domain, TclType::String)
    }

    fn evaluate(&self, input: &dyn AnalysisInputs, budget: &mut Budget) -> EvalAnswer {
        let view = input.invocation();
        let args = match exact_operands(input, view.argument_offset..view.operands.len()) {
            Ok(args) => args,
            Err(answer) => return answer,
        };
        let id = NativeEvalId::Concat;
        match run_core(input, budget, (id, Self::REVISION), Self::NEEDS, |ops| {
            for arg in &args {
                ops.admissible_text(arg)?;
            }
            // 8.5 joins canonical lists as one list, leaving a later list's
            // `#`-led first element unquoted (`concat [list foo] [list #]` is
            // `foo #` there, `foo {#}` from 8.6); the text cannot say whether
            // a word was such a list.
            let release = ops.target().release;
            let hash_led = args.iter().skip(1).any(|arg| {
                let text = ops.as_str(arg);
                text.starts_with("{#") || text.starts_with("\\#")
            });
            if hash_led {
                match release {
                    None => return Err(DeclineReason::ReleaseAmbiguous(Axis::ListRendering)),
                    Some(release)
                        if (tcl_dialect::TclVersion::V8_5..tcl_dialect::TclVersion::V8_6)
                            .contains(&release) =>
                    {
                        return Err(DeclineReason::Unsupported);
                    }
                    Some(_) => {}
                }
            }
            tcl_cmd_core::list::concat(ops, &args).map_err(|error| ops.decline(&error))
        }) {
            Ok((value, target)) => pure_outcome(
                id,
                Self::REVISION,
                value,
                TclType::String,
                DependencyEvidence {
                    release: target.release,
                    ..DependencyEvidence::default()
                },
            ),
            Err(answer) => answer,
        }
    }
}

/// `join list ?joinString?` over the shared list core.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListJoinSemantics;

/// `join list ?joinString?`.
pub static LIST_JOIN: ListJoinSemantics = ListJoinSemantics;

impl ListJoinSemantics {
    const NEEDS: Needs = Needs::LIST_RENDERING.union(Needs::SOURCE_ENCODING);
    const REVISION: u64 = 1;
}

impl CommandSemantics for ListJoinSemantics {
    fn identity(&self) -> &'static str {
        NativeEvalId::ListJoin.as_str()
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::Direct {
            id: NativeEvalId::ListJoin,
        }
    }

    fn transfer(
        &self,
        domain: FactDomain,
        _input: &dyn AnalysisInputs,
        _budget: &mut Budget,
    ) -> TransferAnswer {
        result_type_transfer(domain, TclType::String)
    }

    fn evaluate(&self, input: &dyn AnalysisInputs, budget: &mut Budget) -> EvalAnswer {
        let first = input.invocation().argument_offset;
        let count = input.invocation().operands.len();
        if !(1..=2).contains(&count.saturating_sub(first)) {
            return EvalAnswer::Declined(DeclineReason::Unsupported);
        }
        let args = match exact_operands(input, first..count) {
            Ok(args) => args,
            Err(answer) => return answer,
        };
        let id = NativeEvalId::ListJoin;
        match run_core(input, budget, (id, Self::REVISION), Self::NEEDS, |ops| {
            for arg in &args {
                ops.admissible_text(arg)?;
            }
            // Charged before the core joins, as `lrepeat` is; a list that
            // does not parse is left to the core, which raises.
            if let Ok(elements) = ops.list_elements(&args[0]) {
                let separator = args.get(1).map_or(1, |sep| ops.as_str(sep).len());
                let text = elements
                    .iter()
                    .map(|element| ops.as_str(element).len())
                    .fold(0usize, usize::saturating_add);
                let bytes = separator
                    .saturating_mul(elements.len().saturating_sub(1))
                    .saturating_add(text);
                ops.charge_bytes(u64::try_from(bytes).unwrap_or(u64::MAX))?;
            }
            tcl_cmd_core::list::join(ops, &args[0], args.get(1))
                .map_err(|error| ops.decline(&error))
        }) {
            Ok((value, target)) => pure_outcome(
                id,
                Self::REVISION,
                value,
                TclType::String,
                DependencyEvidence {
                    release: target.release,
                    ..DependencyEvidence::default()
                },
            ),
            Err(answer) => answer,
        }
    }
}

/// `split string ?splitChars?` on the direct route: the list core's split
/// over [`ConstOps`], its pieces rendered as one canonical list, with a
/// non-ASCII operand admitted only where the target decodes source as
/// UTF-8.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitSemantics;

/// `split string ?splitChars?`.
pub static SPLIT: SplitSemantics = SplitSemantics;

impl SplitSemantics {
    /// The axes the core reads.
    pub const NEEDS: Needs = Needs::LIST_RENDERING.union(Needs::SOURCE_ENCODING);
}

impl CommandSemantics for SplitSemantics {
    fn identity(&self) -> &'static str {
        NativeEvalId::ListSplit.as_str()
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::Direct {
            id: NativeEvalId::ListSplit,
        }
    }

    fn transfer(
        &self,
        domain: FactDomain,
        _input: &dyn AnalysisInputs,
        _budget: &mut Budget,
    ) -> TransferAnswer {
        result_type_transfer(domain, TclType::List)
    }

    fn evaluate(&self, input: &dyn AnalysisInputs, budget: &mut Budget) -> EvalAnswer {
        let first = input.invocation().argument_offset;
        let count = input.invocation().operands.len();
        if !(1..=2).contains(&count.saturating_sub(first)) {
            return EvalAnswer::Declined(DeclineReason::Unsupported);
        }
        let args = match exact_operands(input, first..count) {
            Ok(args) => args,
            Err(answer) => return answer,
        };
        match run_core(
            input,
            budget,
            (NativeEvalId::ListSplit, SEARCH_REVISION),
            Self::NEEDS,
            |ops| {
                for arg in &args {
                    ops.admissible_text(arg)?;
                }
                Ok(tcl_cmd_core::list::split(ops, &args[0], args.get(1)))
            },
        ) {
            Ok((value, target)) => pure_outcome(
                NativeEvalId::ListSplit,
                SEARCH_REVISION,
                value,
                TclType::List,
                DependencyEvidence {
                    release: target.release,
                    ..DependencyEvidence::default()
                },
            ),
            Err(answer) => answer,
        }
    }
}

/// `string first needleString haystackString ?startIndex?` on the direct
/// route: the string core's search over [`ConstOps`], the start index read
/// under the admitted grammar, and a non-ASCII operand admitted only where
/// the target decodes source as UTF-8.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StringFirstSemantics;

/// `string first needleString haystackString ?startIndex?`.
pub static STRING_FIRST: StringFirstSemantics = StringFirstSemantics;

impl StringFirstSemantics {
    /// The axes the core reads.
    pub const NEEDS: Needs = Needs::INDEX_GRAMMAR
        .union(Needs::CHAR_INDEXING)
        .union(Needs::SOURCE_ENCODING);
}

impl CommandSemantics for StringFirstSemantics {
    fn identity(&self) -> &'static str {
        NativeEvalId::StringFirst.as_str()
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::Direct {
            id: NativeEvalId::StringFirst,
        }
    }

    fn transfer(
        &self,
        domain: FactDomain,
        _input: &dyn AnalysisInputs,
        _budget: &mut Budget,
    ) -> TransferAnswer {
        result_type_transfer(domain, TclType::Int)
    }

    fn evaluate(&self, input: &dyn AnalysisInputs, budget: &mut Budget) -> EvalAnswer {
        // Operand 0 is the subcommand word.
        let count = input.invocation().operands.len();
        if !(3..=4).contains(&count) {
            return EvalAnswer::Declined(DeclineReason::Unsupported);
        }
        let args = match exact_operands(input, 1..count) {
            Ok(args) => args,
            Err(answer) => return answer,
        };
        let (needle, haystack, start) = (&args[0], &args[1], args.get(2));
        match run_core(
            input,
            budget,
            (NativeEvalId::StringFirst, STRING_FIRST_REVISION),
            Self::NEEDS,
            |ops| {
                let needle_text = ops.admissible_text(needle)?;
                let text = ops.admissible_text(haystack)?;
                let model = match ops.target().character_model {
                    Some(model) => model,
                    None if needle_text.is_ascii() && text.is_ascii() => {
                        tcl_dialect::StringCharacterModel::UnicodeScalars
                    }
                    None => return Err(DeclineReason::ReleaseAmbiguous(Axis::CharIndexing)),
                };
                let work = needle_text
                    .len()
                    .saturating_add(text.len())
                    .saturating_mul(4);
                ops.charge(u64::try_from(work).unwrap_or(u64::MAX))?;
                let bound = match start {
                    Some(start) => {
                        let len = if text.is_ascii() {
                            text.len()
                        } else {
                            model.count(&text)
                        };
                        let bound = ops.index(start, len)?;
                        Some(
                            bound
                                .as_utf8()
                                .and_then(|value| value.parse::<i64>().ok())
                                .ok_or(DeclineReason::MalformedAnswer)?,
                        )
                    }
                    None => None,
                };
                let index = tcl_cmd_core::string::search_text(
                    &tcl_syntax::text::TclText::utf8(text),
                    &tcl_syntax::text::TclText::utf8(needle_text),
                    bound,
                    model,
                    false,
                );
                Ok(ConstValue::int(index))
            },
        ) {
            Ok((value, target)) => pure_outcome(
                NativeEvalId::StringFirst,
                STRING_FIRST_REVISION,
                value,
                TclType::Int,
                DependencyEvidence {
                    numerals: target.numerals,
                    release: target.release,
                    characters: target.character_model,
                    ..DependencyEvidence::default()
                },
            ),
            Err(answer) => answer,
        }
    }
}

/// `string match ?-nocase? pattern string` on the direct route: the glob
/// core over [`ConstOps`], with a non-ASCII operand admitted only where the
/// target decodes source as UTF-8 and, under `-nocase`, only where the
/// release's case tables agree (ASCII).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StringMatchSemantics;

/// `string match ?-nocase? pattern string`.
pub static STRING_MATCH: StringMatchSemantics = StringMatchSemantics;

impl StringMatchSemantics {
    /// The axes the core reads.
    pub const NEEDS: Needs = Needs::COLLATION.union(Needs::SOURCE_ENCODING);
}

impl CommandSemantics for StringMatchSemantics {
    fn identity(&self) -> &'static str {
        NativeEvalId::StringMatch.as_str()
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::Direct {
            id: NativeEvalId::StringMatch,
        }
    }

    fn transfer(
        &self,
        domain: FactDomain,
        _input: &dyn AnalysisInputs,
        _budget: &mut Budget,
    ) -> TransferAnswer {
        result_type_transfer(domain, TclType::Boolean)
    }

    fn evaluate(&self, input: &dyn AnalysisInputs, budget: &mut Budget) -> EvalAnswer {
        // Operand 0 is the subcommand word.
        let count = input.invocation().operands.len();
        if !(3..=4).contains(&count) {
            return EvalAnswer::Declined(DeclineReason::Unsupported);
        }
        let args = match exact_operands(input, 1..count) {
            Ok(args) => args,
            Err(answer) => return answer,
        };
        match run_core(
            input,
            budget,
            (NativeEvalId::StringMatch, SEARCH_REVISION),
            Self::NEEDS,
            |ops| {
                let mut texts = Vec::with_capacity(args.len());
                for arg in &args {
                    texts.push(ops.admissible_text(arg)?);
                }
                // An option word folds case, and beyond ASCII each release
                // folds by its own tables.
                if texts.len() == 3 && texts.iter().any(|text| !text.is_ascii()) {
                    let reason = DeclineReason::ReleaseAmbiguous(Axis::Collation);
                    ops.poison(reason);
                    return Err(reason);
                }
                // The matcher backtracks to one star at a time.
                let [.., pattern, subject] = texts.as_slice() else {
                    return Err(DeclineReason::Unsupported);
                };
                let work = pattern
                    .chars()
                    .count()
                    .saturating_mul(subject.chars().count().saturating_add(1));
                ops.charge(u64::try_from(work).unwrap_or(u64::MAX))?;
                tcl_cmd_core::string::string_match(ops, &args).map_err(|error| ops.decline(&error))
            },
        ) {
            Ok((value, target)) => pure_outcome(
                NativeEvalId::StringMatch,
                SEARCH_REVISION,
                value,
                TclType::Boolean,
                DependencyEvidence {
                    release: target.release,
                    ..DependencyEvidence::default()
                },
            ),
            Err(answer) => answer,
        }
    }
}

/// `format template ?arg …?` on the direct route: the shared format core
/// (`tcl_cmd_core::format::format_cmd_for_release`) over [`ConstOps`] as
/// the target release renders it. A conversion the release lacks is
/// the program's error (`%b` from 8.6, `%p` and `%llu` from 9.0; tclsh 8.4
/// raises `bad field specifier "b"`). Under a profile that names no release
/// the answer is the one every modelled release gives — each release's run
/// must agree, so an unmodified `%d` past 32 bits, the `%#d` prefix or a
/// conversion one release lacks declines with
/// `ReleaseAmbiguous(FormatVerbs)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatTemplateSemantics;

/// `format template ?arg …?`.
pub static FORMAT_TEMPLATE: FormatTemplateSemantics = FormatTemplateSemantics;

impl FormatTemplateSemantics {
    /// The axes the core reads.
    pub const NEEDS: Needs = Needs::FORMAT_VERBS
        .union(Needs::NUMERAL_GRAMMAR)
        .union(Needs::INT_TOWER);

    /// The revision of the registry-owned evaluator: 1 is the shared core.
    const REVISION: u64 = 1;

    /// `args` rendered as `release` renders them.
    fn render(
        input: &dyn AnalysisInputs,
        budget: &mut Budget,
        args: &[ConstValue],
        gated: &[tcl_syntax::format::VersionGatedUse],
        release: tcl_dialect::TclVersion,
    ) -> Result<(ExactValue, TargetSemantics), DeclineReason> {
        if gated.iter().any(|gated| gated.min > release) {
            return Err(DeclineReason::WrongRepresentation);
        }
        run_core_declining(input, budget, Self::NEEDS, |ops| {
            tcl_cmd_core::format::format_cmd_for_release(ops, args, release)
                .map_err(|error| ops.decline(&error))
        })
    }
}

impl CommandSemantics for FormatTemplateSemantics {
    fn identity(&self) -> &'static str {
        NativeEvalId::FormatTemplate.as_str()
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::Direct {
            id: NativeEvalId::FormatTemplate,
        }
    }

    fn transfer(
        &self,
        domain: FactDomain,
        _input: &dyn AnalysisInputs,
        _budget: &mut Budget,
    ) -> TransferAnswer {
        result_type_transfer(domain, TclType::String)
    }

    fn evaluate(&self, input: &dyn AnalysisInputs, budget: &mut Budget) -> EvalAnswer {
        let first = input.invocation().argument_offset;
        let words = input.invocation().operands.len();
        if words <= first {
            // `wrong # args`: the program's error.
            return EvalAnswer::Declined(DeclineReason::Unsupported);
        }
        let template = match exact_operand(input, first) {
            Ok(template) => template,
            Err(answer) => return answer,
        };
        let gated = match template.as_str() {
            Ok(text) => tcl_syntax::format::version_gated_uses(text),
            Err(reason) => return EvalAnswer::Declined(reason),
        };
        let args = match exact_operands(input, first..words) {
            Ok(args) => args,
            Err(answer) => return answer,
        };
        let named = TargetSemantics::of(input.context().profile).release;
        let releases = named.map_or_else(
            || tcl_dialect::TclVersion::ALL.to_vec(),
            |release| vec![release],
        );
        let mut agreed: Option<Result<(ExactValue, TargetSemantics), DeclineReason>> = None;
        for release in releases {
            let rendered = Self::render(input, budget, &args, &gated, release);
            match &agreed {
                None => agreed = Some(rendered),
                Some(earlier) => {
                    let same = match (earlier, &rendered) {
                        (Ok((a, _)), Ok((b, _))) => a == b,
                        (Err(a), Err(b)) => a == b,
                        _ => false,
                    };
                    if !same {
                        return EvalAnswer::Declined(DeclineReason::ReleaseAmbiguous(
                            Axis::FormatVerbs,
                        ));
                    }
                }
            }
        }
        match agreed {
            Some(Ok((value, target))) => pure_outcome(
                NativeEvalId::FormatTemplate,
                Self::REVISION,
                value,
                TclType::String,
                DependencyEvidence {
                    numerals: target.numerals,
                    release: target.release,
                    ..DependencyEvidence::default()
                },
            ),
            Some(Err(reason)) => EvalAnswer::Declined(reason),
            None => EvalAnswer::Declined(DeclineReason::Unsupported),
        }
    }
}

/// `binary format formatString ?arg …?` on the direct route: the shared
/// packer (`tcl_cmd_core::binary::format`) over the arguments' bytes, its
/// output bound (`binary::format_size_bound`) charged before it runs, and
/// the result a byte array by construction, spelt as the string of the
/// characters `U+0000` to `U+00FF` its bytes are. Only what every release
/// the target names packs alike is evaluated, each difference measured on
/// tclsh 8.4 to 9.1:
///
/// - a field letter from its release (`t n m r R q Q` from 8.5); the `u`
///   suffix, which the packer refuses, and every other packer error decline
///   as the program's error;
/// - an integer only as a plain decimal within 64 bits: `binary format c
///   010` is `\x08` up to 8.6 and `\x0a` from 9.0, `0b` and `0o` arrive in
///   8.5 and `1_0` in 9.0, and past 64 bits 8.x raises where 9.x wraps;
/// - a float only as a plain decimal whose value every release reads alike:
///   `d 010` is 10.0 on 8.4 and 9.x and 8.0 on 8.5 and 8.6, an integer
///   spelling reads as an integer from 8.5 (`d -0` is -0.0 on 8.4 and 0.0
///   after), past the double range or below its normal range 8.4 raises, and
///   a single-precision value past `FLT_MAX` is clamped by 8.x and packed as
///   an infinity by 9.x; a float field without a count takes its whole
///   argument, where the packer would take a list's first element;
/// - a character above `U+00FF` in an argument, which crosses to bytes by
///   the release's rule;
/// - `x*` and an `@` without a count, which C Tcl refuses and the packer
///   does not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BinaryFormatSemantics;

/// `binary format formatString ?arg …?`.
pub static BINARY_FORMAT: BinaryFormatSemantics = BinaryFormatSemantics;

impl BinaryFormatSemantics {
    /// The axes the route reads: the field set, the crossing of characters
    /// to bytes, and the source decoding of a non-ASCII operand.
    pub const NEEDS: Needs = Needs::BINARY_FIELDS
        .union(Needs::BYTE_STRINGS)
        .union(Needs::SOURCE_ENCODING);

    /// The revision of the registry-owned evaluator.
    const REVISION: u64 = 1;

    /// Whether `text` is an integer every release reads alike: a plain
    /// decimal, optionally signed and surrounded by whitespace, with no
    /// leading zero, within 64 bits.
    fn plain_integer(text: &str) -> bool {
        let text = text.trim_matches(|c: char| c.is_ascii_whitespace());
        let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
        !digits.is_empty()
            && digits.bytes().all(|b| b.is_ascii_digit())
            && (digits == "0" || !digits.starts_with('0'))
            && text.parse::<i64>().is_ok()
    }

    /// Whether `text` is a float every release reads as one value: a plain
    /// decimal mantissa (no leading zero before another digit) with an
    /// optional exponent, whose value is zero from zero digits or a normal
    /// double — within single precision for a single-precision field — and
    /// whose integer spelling, which 8.5 on reads as an integer first, is
    /// exact in a double and not a negative zero.
    fn plain_float(text: &str, single: bool) -> bool {
        let text = text.trim_matches(|c: char| c.is_ascii_whitespace());
        let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
        let (mantissa, exponent) = match unsigned.find(['e', 'E']) {
            Some(at) => (&unsigned[..at], Some(&unsigned[at + 1..])),
            None => (unsigned, None),
        };
        let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        let digits = |part: &str| part.bytes().all(|b| b.is_ascii_digit());
        let exponent_ok = exponent.is_none_or(|exponent| {
            let exponent = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
            !exponent.is_empty() && digits(exponent)
        });
        if whole.len() + fraction.len() == 0
            || !digits(whole)
            || !digits(fraction)
            || !exponent_ok
            || (whole.len() > 1 && whole.starts_with('0'))
        {
            return false;
        }
        let Ok(value) = text.parse::<f64>() else {
            return false;
        };
        let zero_digits = mantissa.bytes().all(|b| matches!(b, b'0' | b'.'));
        let in_range = if value == 0.0 {
            zero_digits
        } else {
            value.is_finite()
                && value.abs() >= f64::MIN_POSITIVE
                && (!single || value.abs() <= f64::from(f32::MAX))
        };
        let integer_spelling = !mantissa.contains('.') && exponent.is_none();
        in_range
            && (!integer_spelling
                || (!(value == 0.0 && value.is_sign_negative())
                    && value.abs() <= 9_007_199_254_740_992.0))
    }

    /// The decline for a field, or a value one takes, that the target's
    /// releases do not all pack alike, when there is one. A format or an
    /// argument the packer refuses is left for the packer to refuse.
    fn field_decline(
        release: Option<tcl_dialect::TclVersion>,
        format: &str,
        args: &[String],
    ) -> Option<DeclineReason> {
        let mut next = args.iter();
        for field in tcl_cmd_core::binary::specifiers(format.as_bytes(), false) {
            if let Some(floor) = tcl_cmd_core::binary::specifier_min_version(field.letter)
                && release.is_none_or(|release| release < floor)
            {
                return Some(DeclineReason::ReleaseAmbiguous(Axis::Availability(
                    tcl_dialect::model::SpecSurface::TCL85_PLUS[0],
                )));
            }
            let counted = field.star || field.count.is_some();
            match field.letter {
                b'x' if field.star => return Some(DeclineReason::WrongRepresentation),
                b'@' if !counted => return Some(DeclineReason::WrongRepresentation),
                b'x' | b'X' | b'@' => {}
                b'a' | b'A' | b'b' | b'B' | b'h' | b'H' => {
                    next.next();
                }
                letter => {
                    // A missing argument is the packer's error to raise.
                    let arg = next.next()?;
                    let float = matches!(letter, b'f' | b'r' | b'R' | b'd' | b'q' | b'Q');
                    let single = matches!(letter, b'f' | b'r' | b'R');
                    let plain = |value: &str| {
                        if float {
                            Self::plain_float(value, single)
                        } else {
                            Self::plain_integer(value)
                        }
                    };
                    let readable = if counted {
                        let Ok(elements) = tcl_syntax::list::split_list(arg) else {
                            return None;
                        };
                        let used = field.count.unwrap_or(elements.len()).min(elements.len());
                        elements[..used].iter().all(|element| plain(element))
                    } else {
                        plain(arg)
                    };
                    if !readable {
                        return Some(DeclineReason::ReleaseAmbiguous(Axis::NumeralGrammar));
                    }
                }
            }
        }
        None
    }

    fn evaluate_format(input: &dyn AnalysisInputs, budget: &mut Budget) -> EvalAnswer {
        let view = input.invocation();
        let first = view.argument_offset;
        if view.operands.len() <= first {
            // `wrong # args`: the program's error.
            return EvalAnswer::Declined(DeclineReason::WrongRepresentation);
        }
        let words = match exact_operands(input, first..view.operands.len()) {
            Ok(words) => words,
            Err(answer) => return answer,
        };
        let mut ops = match ConstOps::admit(input.context(), budget, Self::NEEDS) {
            Ok(ops) => ops,
            Err(reason) => return EvalAnswer::Declined(reason),
        };
        let target = *ops.target();
        let texts = match words
            .iter()
            .map(|word| ops.admissible_text(word).map(|text| text.to_string()))
            .collect::<Result<Vec<_>, _>>()
        {
            Ok(texts) => texts,
            Err(reason) => return EvalAnswer::Declined(reason),
        };
        let Some((format, args)) = texts.split_first() else {
            return EvalAnswer::Declined(DeclineReason::WrongRepresentation);
        };
        if let Some(reason) = Self::field_decline(target.release, format, args) {
            return EvalAnswer::Declined(reason);
        }
        let Some(bytes) = args
            .iter()
            .map(|arg| {
                arg.chars()
                    .map(|c| u8::try_from(u32::from(c)).ok())
                    .collect::<Option<Vec<u8>>>()
            })
            .collect::<Option<Vec<Vec<u8>>>>()
        else {
            return EvalAnswer::Declined(DeclineReason::ReleaseAmbiguous(Axis::ByteStrings));
        };
        let refs: Vec<&[u8]> = bytes.iter().map(Vec::as_slice).collect();
        // The output is allocated before it is packed: its bound is charged
        // first, so a count no budget pays for is never allocated.
        let bound = tcl_cmd_core::binary::format_size_bound(format.as_bytes(), &refs);
        if let Err(reason) = ops.charge_bytes(bound) {
            return EvalAnswer::Declined(reason);
        }
        let Ok(packed) = tcl_cmd_core::binary::format(format.as_bytes(), &refs) else {
            return EvalAnswer::Declined(DeclineReason::WrongRepresentation);
        };
        if let Err(reason) = ops.charge(u64::try_from(packed.len()).unwrap_or(u64::MAX)) {
            return EvalAnswer::Declined(reason);
        }
        let text: String = packed.iter().copied().map(char::from).collect();
        let value = ConstValue::bytes(text.as_bytes(), super::const_ops::Representation::ByteArray);
        match ops.take(value) {
            Ok(value) => pure_outcome(
                NativeEvalId::BinaryFormat,
                Self::REVISION,
                value,
                TclType::ByteArray,
                DependencyEvidence {
                    release: target.release,
                    ..DependencyEvidence::default()
                },
            ),
            Err(reason) => EvalAnswer::Declined(reason),
        }
    }
}

impl CommandSemantics for BinaryFormatSemantics {
    fn identity(&self) -> &'static str {
        NativeEvalId::BinaryFormat.as_str()
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::Direct {
            id: NativeEvalId::BinaryFormat,
        }
    }

    fn transfer(
        &self,
        domain: FactDomain,
        _input: &dyn AnalysisInputs,
        _budget: &mut Budget,
    ) -> TransferAnswer {
        result_type_transfer(domain, TclType::ByteArray)
    }

    fn evaluate(&self, input: &dyn AnalysisInputs, budget: &mut Budget) -> EvalAnswer {
        Self::evaluate_format(input, budget)
    }
}

/// `binary encode format data` on the direct route, for the `base64` and
/// `hex` formats without options: the shared encoders
/// (`tcl_cmd_core::binary::base64_encode`, `hex_encode`) over the data's
/// bytes, the result ASCII text. tclsh 8.6 to 9.1 encode a byte string
/// alike (`binary encode base64 abc` is `YWJj`, `binary encode hex
/// "a\xff"` is `61ff`); a character above `U+00FF` crosses to bytes by the
/// release's rule, so it declines, as do `uuencode`, an option, and a
/// format the command refuses, which is the program's error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BinaryEncodeSemantics;

/// `binary encode format ?-option value …? data`.
pub static BINARY_ENCODE: BinaryEncodeSemantics = BinaryEncodeSemantics;

impl BinaryEncodeSemantics {
    /// The axes the route reads: the crossing of characters to bytes, and
    /// the source decoding of a non-ASCII operand.
    pub const NEEDS: Needs = Needs::BYTE_STRINGS.union(Needs::SOURCE_ENCODING);

    /// The revision of the registry-owned evaluator.
    const REVISION: u64 = 1;

    fn evaluate_encode(input: &dyn AnalysisInputs, budget: &mut Budget) -> EvalAnswer {
        let view = input.invocation();
        let first = view.argument_offset;
        // Exactly the format and the data: an option, or `wrong # args`,
        // is not evaluated.
        if view.operands.len() != first + 2 {
            return EvalAnswer::Declined(DeclineReason::Unsupported);
        }
        let words = match exact_operands(input, first..view.operands.len()) {
            Ok(words) => words,
            Err(answer) => return answer,
        };
        let mut ops = match ConstOps::admit(input.context(), budget, Self::NEEDS) {
            Ok(ops) => ops,
            Err(reason) => return EvalAnswer::Declined(reason),
        };
        let target = *ops.target();
        let texts = match words
            .iter()
            .map(|word| ops.admissible_text(word).map(|text| text.to_string()))
            .collect::<Result<Vec<_>, _>>()
        {
            Ok(texts) => texts,
            Err(reason) => return EvalAnswer::Declined(reason),
        };
        let [format, data] = texts.as_slice() else {
            return EvalAnswer::Declined(DeclineReason::Unsupported);
        };
        let Some(bytes) = data
            .chars()
            .map(|c| u8::try_from(u32::from(c)).ok())
            .collect::<Option<Vec<u8>>>()
        else {
            return EvalAnswer::Declined(DeclineReason::ReleaseAmbiguous(Axis::ByteStrings));
        };
        // Either encoding at most doubles its input: the bound is charged
        // before the output is allocated.
        let bound = u64::try_from(bytes.len())
            .unwrap_or(u64::MAX)
            .saturating_mul(2)
            .saturating_add(4);
        if let Err(reason) = ops.charge_bytes(bound) {
            return EvalAnswer::Declined(reason);
        }
        let encoded = match format.as_str() {
            "base64" => tcl_cmd_core::binary::base64_encode(&bytes, 0, b""),
            "hex" => tcl_cmd_core::binary::hex_encode(&bytes),
            _ => return EvalAnswer::Declined(DeclineReason::Unsupported),
        };
        if let Err(reason) = ops.charge(u64::try_from(encoded.len()).unwrap_or(u64::MAX)) {
            return EvalAnswer::Declined(reason);
        }
        let Ok(text) = String::from_utf8(encoded) else {
            return EvalAnswer::Declined(DeclineReason::NotText);
        };
        match ops.take(ConstValue::text(&text)) {
            Ok(value) => pure_outcome(
                NativeEvalId::BinaryEncode,
                Self::REVISION,
                value,
                TclType::String,
                DependencyEvidence {
                    release: target.release,
                    ..DependencyEvidence::default()
                },
            ),
            Err(reason) => EvalAnswer::Declined(reason),
        }
    }
}

impl CommandSemantics for BinaryEncodeSemantics {
    fn identity(&self) -> &'static str {
        NativeEvalId::BinaryEncode.as_str()
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::Direct {
            id: NativeEvalId::BinaryEncode,
        }
    }

    fn transfer(
        &self,
        domain: FactDomain,
        _input: &dyn AnalysisInputs,
        _budget: &mut Budget,
    ) -> TransferAnswer {
        result_type_transfer(domain, TclType::String)
    }

    fn evaluate(&self, input: &dyn AnalysisInputs, budget: &mut Budget) -> EvalAnswer {
        Self::evaluate_encode(input, budget)
    }
}

/// A specialisation that declares the shared expression engine under a
/// language profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExpressionRoute {
    /// The language whose arithmetic the engine runs under.
    pub language: LanguageProfileId,
}

/// `expr arg ?arg …?`.
pub static EXPR: ExpressionRoute = ExpressionRoute {
    language: LanguageProfileId::TclExpr,
};

/// A BPF-Tcl expression. The route never evaluates in the analyser: see
/// [`ExpressionRoute::assemble`].
pub static BPF_EXPR: ExpressionRoute = ExpressionRoute {
    language: LanguageProfileId::BpfExpr,
};

/// What `expr`'s argument words assemble to, as the command specifies:
/// one braced word is the expression text, whose `$name` reads the
/// engine performs through `variable`; any other word reaches the
/// engine already substituted; several words join with one space.
#[derive(Debug, Clone, PartialEq)]
pub enum ExpressionSource {
    /// One braced word: its text, and where the text starts in the word's
    /// source (one past the opening brace), for anchoring a position of
    /// the parsed expression back to the word.
    Braced {
        /// The expression text.
        text: String,
        /// The text's byte offset in the operand's source word.
        base: usize,
    },
    /// Any other shape: every word's substituted value, joined with one
    /// space. `expr` parses the result as an expression, so its `$name`
    /// reads and `[…]` scripts run a second time — Tcl's double
    /// substitution of an unbraced argument.
    Substituted(ExactValue),
}

impl ExpressionSource {
    /// The expression text the engine parses.
    ///
    /// # Errors
    ///
    /// `NotText` when an assembled value's bytes are not text.
    pub fn text(&self) -> Result<&str, DeclineReason> {
        match self {
            Self::Braced { text, .. } => Ok(text),
            Self::Substituted(value) => value.as_str(),
        }
    }
}

impl ExpressionRoute {
    /// The revision of the expression route's evaluation: 1 is the shared
    /// engine's full value under the analysis services.
    pub const REVISION: u64 = 1;

    /// Assemble the invocation's argument words into the expression the
    /// engine evaluates.
    ///
    /// Only Tcl's own arithmetic is evaluated here: under
    /// [`LanguageProfileId::BpfExpr`] the route declines `Unsupported`,
    /// because BPF-Tcl's signed division truncates towards zero (`-7 / 2`
    /// is `-3`) where Tcl floors (`-4` on every release from 8.4 to 9.1),
    /// and the BPF arithmetic adapter is the BPF frontend's
    /// (`docs/design/compiler/ebpf-backend.md`): a Tcl engine result is
    /// never a BPF constant.
    ///
    /// # Errors
    ///
    /// `Pending` while an argument word is pending; `Declined` with the
    /// reason an argument word is not an exact value (a finite set the
    /// lift could not pin is `CorrelatedSets`), or `Unsupported` for no
    /// argument at all — the program's `wrong # args` — and for a language
    /// the engine does not evaluate.
    pub fn assemble(&self, input: &dyn AnalysisInputs) -> Result<ExpressionSource, EvalAnswer> {
        if self.language != LanguageProfileId::TclExpr {
            return Err(EvalAnswer::Declined(DeclineReason::Unsupported));
        }
        let words = input.invocation().operands.len();
        if words == 0 {
            return Err(EvalAnswer::Declined(DeclineReason::Unsupported));
        }
        let braced = if words == 1 {
            input
                .word_structure(OperandId(0))
                .ok()
                .filter(|structure| structure.braced)
        } else {
            None
        };
        if let Some(structure) = braced {
            let value = exact_operand(input, 0)?;
            let text = value.as_str().map_err(EvalAnswer::Declined)?.to_owned();
            let base = match structure.parts.as_slice() {
                [WordPart::Literal { span, .. }] => span.start() as usize,
                _ => 1,
            };
            return Ok(ExpressionSource::Braced { text, base });
        }
        let mut values = (0..words).map(|index| exact_operand(input, index));
        let first = values
            .next()
            .unwrap_or(Err(EvalAnswer::Declined(DeclineReason::Unsupported)))?;
        let mut rest = values.peekable();
        if rest.peek().is_none() {
            return Ok(ExpressionSource::Substituted(first));
        }
        let mut bytes = first.bytes;
        for value in rest {
            bytes.push(b' ');
            bytes.extend_from_slice(&value?.bytes);
        }
        Ok(ExpressionSource::Substituted(ExactValue {
            bytes,
            numeric: None,
            representation: super::answers::RepresentationEvidence::Unknown,
        }))
    }
}

impl CommandSemantics for ExpressionRoute {
    fn identity(&self) -> &'static str {
        match self.language {
            LanguageProfileId::TclExpr => "expression:tcl",
            LanguageProfileId::BpfExpr => "expression:bpf",
        }
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::Expression {
            language: self.language,
        }
    }

    /// The `$name` operands of the assembled expression, element-qualified
    /// (`a(k)` for a constant key), parsed under the context's profile. An
    /// argument that is not yet an exact value reads nothing here: the
    /// lift counts that operand itself.
    fn variable_reads(&self, input: &dyn AnalysisInputs) -> Vec<String> {
        let Ok(source) = self.assemble(input) else {
            return Vec::new();
        };
        let Ok(text) = source.text() else {
            return Vec::new();
        };
        let profile = input.context().profile;
        let node = tcl_syntax::expr::parser::parse_expr_for_profile(text, profile);
        let mut reads: Vec<String> = node
            .vars_element_qualified_with_config(tcl_lexer::LexerConfig::for_profile(profile))
            .into_iter()
            .collect();
        reads.sort_unstable();
        reads
    }
}

/// A command declared to write its named targets with no route to
/// evaluate the written value: `evaluate` declines with the given
/// reason, and the driver's conservative fallback — the same one an
/// undeclared write takes — is what widens each target's value, so the
/// declaration classifies the command and leaves the lattice answer as it
/// was. Its existence transfer is a may-bind of each target, as the kind the
/// command writes: the place may be bound afterwards, and never loses a
/// binding it had. A command that may also unbind its target declares no
/// kind and keeps the generic transfer, whose widening to may-bound is
/// that answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MayWriteSemantics {
    /// The roles whose operands this call may write.
    pub targets: &'static [ArgRole],
    /// Why no route reads the written value.
    pub reason: NoRouteReason,
    /// What the call binds a target as; `None` when it may unbind the
    /// target instead.
    pub kind: Option<BindingKind>,
}

/// `file stat name varName`: an array of the file's attributes.
pub static FILE_STAT: MayWriteSemantics = MayWriteSemantics {
    targets: &[ArgRole::VarWrite],
    reason: NoRouteReason::Platform,
    kind: Some(BindingKind::Array),
};

/// `file lstat name varName`: the same platform-decided array as `stat`.
pub static FILE_LSTAT: MayWriteSemantics = FILE_STAT;

/// `file tempfile ?nameVar? ?template?`: the platform names the file, a
/// scalar.
pub static FILE_TEMPFILE: MayWriteSemantics = MayWriteSemantics {
    targets: &[ArgRole::VarWrite],
    reason: NoRouteReason::Platform,
    kind: Some(BindingKind::Scalar),
};

/// `gets channelId ?varName?` / `chan gets channelId ?varName?`: the
/// channel's next line is a value the source decides.
pub static GETS: MayWriteSemantics = MayWriteSemantics {
    targets: &[ArgRole::VarWrite],
    reason: NoRouteReason::Declared,
    kind: Some(BindingKind::Scalar),
};

/// `array default exists|get|set|unset arrayName ?value?` (from 9.0): `set`
/// makes the name an array when it is absent (`array default set d 7`
/// leaves an empty array `d`), the other verbs keep the place, and none
/// writes an element's value.
pub static ARRAY_DEFAULT: MayWriteSemantics = MayWriteSemantics {
    targets: &[ArgRole::VarWrite],
    reason: NoRouteReason::Declared,
    kind: Some(BindingKind::Array),
};

/// `vwait varName`: the event loop writes `varName` from whichever event
/// fires first. The wait also ends on an unset (`Tcl_VwaitObjCmd` traces
/// `TCL_TRACE_UNSETS` too: `set x 1; after 0 {unset x}; vwait x` leaves no
/// `x` on 8.4 to 9.1), so it declares no kind and its existence transfer
/// stays generic.
pub static VWAIT: MayWriteSemantics = MayWriteSemantics {
    targets: &[ArgRole::VarWrite],
    reason: NoRouteReason::Declared,
    kind: None,
};

/// `tk_optionMenu pathName varName value ?value ...?`: the widget writes
/// `varName` from the option the user picks.
pub static TK_OPTION_MENU: MayWriteSemantics = MayWriteSemantics {
    targets: &[ArgRole::VarWrite],
    reason: NoRouteReason::Declared,
    kind: Some(BindingKind::Scalar),
};

/// `trace add|remove|variable|vdelete … commandPrefix`: the traced place
/// becomes externally mutable through the callback the call installs —
/// `NoRouteReason::Callback`, the same reason `regsub -command` declares.
/// A traced variable may be a scalar or an array.
pub static TRACE: MayWriteSemantics = MayWriteSemantics {
    targets: &[ArgRole::VarWrite],
    reason: NoRouteReason::Callback,
    kind: Some(BindingKind::Either),
};

/// A command that writes nothing and has no route, for the reason the
/// inventory records: `evaluate` declines with it and every transfer is
/// generic, so the declaration classifies the command and leaves the
/// lattice's answer as it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoRouteSemantics {
    /// Why no route evaluates the command.
    pub reason: NoRouteReason,
}

/// A value the host platform decides — its byte order, its file system,
/// its clock, the installation it runs — which no source fixes
/// (`Needs::PLATFORM`, and the `WALL_CLOCK` exclusion the platform owns).
pub static PLATFORM_DECIDED: NoRouteSemantics = NoRouteSemantics {
    reason: NoRouteReason::Platform,
};

/// A value the program's run decides rather than its words: the
/// interpreter's own state (`info exists`, `namespace current`, `package
/// present`), a widget's (`listbox get`), a channel's or an event queue's,
/// or the traffic an iRule sees (`HTTP::host`). The author declares no
/// route: none over the words can read it.
pub static STATE_DECIDED: NoRouteSemantics = NoRouteSemantics {
    reason: NoRouteReason::Declared,
};

/// A value its words decide, for which no route is authored yet: the state
/// of most pure commands, a shared core the runtimes run among them, until
/// a route proven against the release's `tclsh` (or the package's own
/// implementation) is declared.
pub static ROUTE_UNAUTHORED: NoRouteSemantics = NoRouteSemantics {
    reason: NoRouteReason::Unauthored,
};

/// A command that runs a script or a command prefix its caller passes
/// (`dict for`, `struct::list map`): a callback, which needs a declared
/// route of its own.
pub static RUNS_A_CALLBACK: NoRouteSemantics = NoRouteSemantics {
    reason: NoRouteReason::Callback,
};

/// `::tcl::unsupported::grapheme next|prev string indexVar` (9.1): the
/// cursor steps over grapheme-cluster boundaries, which no table the
/// runtimes or the shared cores carry describes, so no route is
/// authored; it writes the index variable, a scalar.
pub static GRAPHEME_CURSOR: MayWriteSemantics = MayWriteSemantics {
    targets: &[ArgRole::VarWrite],
    reason: NoRouteReason::Unauthored,
    kind: Some(BindingKind::Scalar),
};

/// `tcl_findLibrary … varName` and `tcltest::normalizePath pathVar`: the
/// file system decides the directory or the normalised path written.
pub static WRITES_A_HOST_PATH: MayWriteSemantics = MayWriteSemantics {
    targets: &[ArgRole::VarWrite],
    reason: NoRouteReason::Platform,
    kind: Some(BindingKind::Scalar),
};

impl CommandSemantics for NoRouteSemantics {
    fn identity(&self) -> &'static str {
        match self.reason {
            NoRouteReason::Declared => "no-route:declared",
            NoRouteReason::Unauthored => "no-route:unauthored",
            NoRouteReason::FormUnsupported => "no-route:form-unsupported",
            NoRouteReason::Callback => "no-route:callback",
            NoRouteReason::Platform => "no-route:platform",
        }
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::None {
            reason: self.reason,
        }
    }
}

impl CommandSemantics for MayWriteSemantics {
    fn identity(&self) -> &'static str {
        "may_write"
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::None {
            reason: self.reason,
        }
    }

    fn store_targets(&self, input: &dyn AnalysisInputs) -> Vec<TargetId> {
        let view = input.invocation();
        self.targets
            .iter()
            .flat_map(|role| view.operands_with_role(*role))
            .map(TargetId)
            .collect()
    }

    /// A may-bind of each target on the normal completion, as `unset`'s
    /// transfer is an unbind of each; every other domain, and a command
    /// that may unbind its target, is generic.
    fn transfer(
        &self,
        domain: FactDomain,
        input: &dyn AnalysisInputs,
        _budget: &mut Budget,
    ) -> TransferAnswer {
        let (FactDomain::Existence, Some(kind)) = (domain, self.kind) else {
            return TransferAnswer::Generic;
        };
        TransferAnswer::Existence(ExistenceTransfer {
            paths: vec![CompletionPath {
                completion: crate::completion::CompletionCodeDomain::Exact(&[
                    crate::completion::CompletionCode::Ok,
                ]),
                outcomes: self
                    .store_targets(input)
                    .into_iter()
                    .map(|target| (target, ExistenceOutcome::MayBind(kind)))
                    .collect(),
            }],
        })
    }
}

/// `foreachLine varName filename body`: the same loop shape `foreach`
/// declares, over the file `filename` names rather than a Tcl list — a
/// source no route reads (TIP 670). The structured lowering (`tcl-compiler`'s
/// `lower_foreach_line`) already turns every statically-bodied call into a
/// plain `Statement::Foreach`, so this plan is read only for the dynamic-body
/// fallback call the registry still resolves by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ForeachLineSemantics;

/// `foreachLine`.
pub static FOREACH_LINE: ForeachLineSemantics = ForeachLineSemantics;

impl CommandSemantics for ForeachLineSemantics {
    fn identity(&self) -> &'static str {
        "iterate:foreach_line"
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::None {
            reason: NoRouteReason::Unauthored,
        }
    }

    fn structure(&self, input: &dyn AnalysisInputs) -> PlanAnswer {
        let view = input.invocation();
        let InvocationLayout::Source = view.layout else {
            // The CFG's own synthetic loop header always names its command
            // `foreach`/`lmap`/`dict for`/`dict map` (`cfg_lower.rs`), never
            // the originating surface command, so this specialisation is
            // never asked for a `LoopHeader` plan today.
            return PlanAnswer::NoStructure;
        };
        let first = view.argument_offset;
        if view.operands.len() != first + 3 {
            return PlanAnswer::Declined(DeclineReason::WrongRepresentation);
        }
        PlanAnswer::Iterate(IterationPlan {
            binders: vec![Binder {
                name: BinderName::Operand(OperandId(first)),
                kind: BindingKind::Scalar,
            }],
            // Not `IterableKind::List`: the operand is a filename, and
            // reading it as a list would misreport the file's own name as
            // its contents. `Vendor` is the shared "opaque collection, no
            // known cardinality" shape.
            iterable: IterableKind::Vendor {
                collection: OperandId(first + 1),
                cardinality: None,
            },
            body: Some(BodyPlan {
                body: OperandId(first + 2),
                frame: FrameLevel::Relative(0),
            }),
            exit: ExitRule::Exhaustion,
            zero_iterations_bind: false,
            // Its body absorbs what `foreach`'s does (TIP 670's reference
            // implementation is a `foreach`-shaped `while` over `gets`), and
            // it yields the empty string.
            completion: CompletionProtocol::Absorb(super::iteration::LOOP_ABSORBED),
            result: super::iteration::LoopResult::Empty,
        })
    }
}

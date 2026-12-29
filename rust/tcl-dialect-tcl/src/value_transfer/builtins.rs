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

//! The Tcl core's per-command value specialisations: the direct routes of
//! `string range`, `string length`, `string first` and `string match`, the
//! expression route `expr` declares, the may-write declarations of `file
//! stat`, `gets`, `array default`, `vwait`, `trace` and the grapheme cursor,
//! and `foreachLine`'s loop plan. The shared implementations they name are
//! the registry's ([`tcl_registry::value_transfer::builtins`]).

use tcl_registry::arg_role::ArgRole;
use tcl_registry::frame_effect::FrameLevel;
use tcl_registry::types::TclType;

use tcl_registry::value_transfer::CommandSemantics;
use tcl_registry::value_transfer::answers::{
    Binder, BinderName, BindingKind, BodyPlan, CompletionOutcome, CompletionProtocol,
    DependencyEvidence, EvalAnswer, ExactValueOrUnavailable, ExitRule, InvocationOutcome,
    IterableKind, IterationPlan, PlanAnswer, RouteIdentity, TransferAnswer, TypeFacts,
};
use tcl_registry::value_transfer::const_ops::{ConstOps, Needs};
use tcl_registry::value_transfer::context::Budget;
use tcl_registry::value_transfer::decline::{Axis, DeclineReason, NoRouteReason};
use tcl_registry::value_transfer::inputs::{
    AnalysisInputs, FactDomain, InvocationLayout, OperandId,
};
use tcl_registry::value_transfer::publication::stopped;
use tcl_registry::value_transfer::route::{EvalRoute, LanguageProfileId, NativeEvalId};

use tcl_registry::value_transfer::ConditionalSourceRepresentation;
use tcl_registry::value_transfer::builtins::{
    ExpressionRoute, MayWriteSemantics, exact_operands, pure_outcome, result_type_transfer,
    run_core,
};
use tcl_syntax::value::ValueOps as _;

/// The revision of the registry-owned `string range` evaluator.
const STRING_RANGE_REVISION: u64 = 1;

/// The revision of the registry-owned `string length` evaluator: 1 is the
/// shared string core over `ConstOps`.
const LIST_AND_LENGTH_REVISION: u64 = 1;

/// The revision of the registry-owned `string first` and `string match`
/// evaluators.
const SEARCH_REVISION: u64 = 1;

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
        .union(Needs::CHAR_MODEL)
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
        let computed = ops.admissible_text(subject).and_then(|_| {
            let len = ops
                .native_char_len(subject)
                .map_err(|error| ops.decline(&error.into()))?;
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

    fn conditional_source_representation(
        &self,
        input: &dyn AnalysisInputs,
    ) -> Option<ConditionalSourceRepresentation> {
        let invocation = input.invocation();
        (invocation.operands.len() == 2
            && invocation.operand(OperandId(1)).is_some_and(|operand| {
                operand.kind == tcl_registry::invocation_words::InvocationWordKind::Dynamic
            }))
        .then_some(ConditionalSourceRepresentation::IntegerResult { target: None })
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
                tcl_cmd_core::string::length(ops, &subject).map_err(|error| ops.decline(&error))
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
        .union(Needs::CHAR_MODEL)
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
            (NativeEvalId::StringFirst, SEARCH_REVISION),
            Self::NEEDS,
            |ops| {
                let needle_text = ops.admissible_text(needle)?;
                ops.admissible_text(haystack)?;
                let len = ops
                    .native_char_len(haystack)
                    .map_err(|error| ops.decline(&error.into()))?;
                // The naive search's comparisons, at worst.
                let work = needle_text.chars().count().saturating_mul(len);
                ops.charge(u64::try_from(work).unwrap_or(u64::MAX))?;
                let start = match start {
                    Some(start) => Some(ops.index(start, len)?),
                    None => None,
                };
                let numbers = ops.index_numbers();
                tcl_cmd_core::string::first(ops, needle, haystack, start.as_ref(), numbers)
                    .map_err(|error| ops.decline(&error))
            },
        ) {
            Ok((value, target)) => pure_outcome(
                NativeEvalId::StringFirst,
                SEARCH_REVISION,
                value,
                TclType::Int,
                DependencyEvidence {
                    numerals: target.numerals,
                    release: target.release,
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

/// `expr arg ?arg …?`.
pub static EXPR: ExpressionRoute = ExpressionRoute {
    language: LanguageProfileId::TclExpr,
};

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

/// `trace add|remove|variable|vdelete … commandPrefix`: the traced place
/// becomes externally mutable through the callback the call installs —
/// `NoRouteReason::Callback`, the same reason `regsub -command` declares.
/// A traced variable may be a scalar or an array.
pub static TRACE: MayWriteSemantics = MayWriteSemantics {
    targets: &[ArgRole::VarWrite],
    reason: NoRouteReason::Callback,
    kind: Some(BindingKind::Either),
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

/// `foreachLine varName filename body`: the same loop shape `foreach`
/// declares, over the file `filename` names rather than a Tcl list — a
/// source no route reads (TIP 670). The structured lowering (`tcl-unit`'s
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
            completion: CompletionProtocol::Absorb(
                tcl_registry::value_transfer::iteration::LOOP_ABSORBED,
            ),
            result: tcl_registry::value_transfer::iteration::LoopResult::Empty,
        })
    }
}

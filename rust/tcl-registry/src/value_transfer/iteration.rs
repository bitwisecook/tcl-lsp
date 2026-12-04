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

//! The list-iteration protocol `foreach` and `lmap` declare explicitly, and
//! the loop rule every iteration plan shares.
//!
//! Iteration is never derived: `VarWriteTyping::ElementsOf` states a type
//! relationship and `LOOP_LIST_HEADER` a CFG shape, and neither says how
//! the binders are bound, padded, or what ends the loop. The declaration
//! here answers the synthetic loop header the CFG builder emits — its
//! operands are the iterable words in group order and its binders the
//! names defined per iteration — which is what the solver's per-element
//! transfer consumes — and the source layout: the var-list word's names,
//! the one list, and the body.
//!
//! The loop rule is what a loop does with each completion of its body and
//! what it yields when it completes normally ([`IterationPlan::step`],
//! [`LoopResult::of`]). Measured under tclsh 8.4 to 9.1 (`lmap` from 8.6,
//! `-level` from 8.5):
//!
//! ```tcl
//! foreach x {1 2 3} {set y $x; break}               ;# 0; y is 1, x is 1
//! foreach x {1 2 3} {set y $x; continue; set y no}  ;# 0; y is 3
//! foreach x {1 2} {set y $x; error boom}            ;# 1, boom; y is 1
//! foreach x {1 2} {return -level 0 -code 5 v}       ;# 5, v
//! foreach x {1 2} {return -code break}              ;# 2 in a procedure
//! lmap x {1 2 3 4} {if {$x == 2} continue; if {$x == 4} break; set x}   ;# 1 3
//! ```

use crate::completion::CompletionCode;

use super::CommandSemantics;
use super::answers::{
    Binder, BinderName, BindingKind, BodyPlan, CompletionOutcome, CompletionProtocol,
    ExactValueOrUnavailable, Existence, ExitRule, FactBounds, IterableKind, IterationPlan,
    ListGroup, PlanAnswer,
};
use super::const_ops::TargetSemantics;
use super::decline::{DeclineReason, NoRouteReason};
use super::inputs::{AnalysisInputs, FactDomain, FactView, InvocationLayout, OperandId};
use super::route::EvalRoute;
use crate::frame_effect::FrameLevel;
use crate::types::TclType;

/// The completion codes a loop body absorbs: `break` ends the loop and
/// `continue` the iteration, and every other code the body completes with is
/// the loop's own. Every loop the registry declares absorbs these two.
pub const LOOP_ABSORBED: &[CompletionCode] = &[CompletionCode::Break, CompletionCode::Continue];

/// What a loop does after one run of its body, by how the body completed
/// ([`IterationPlan::step`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopStep {
    /// The body completed normally: the iteration yields the body's result
    /// and the loop goes on.
    Next,
    /// The body completed with an absorbed code that ends the iteration
    /// alone (`continue`): the iteration yields nothing and the loop goes on.
    Skip,
    /// The body completed with an absorbed `break`: the loop completes
    /// normally with what the iterations before it yielded.
    Exit,
    /// Any other completion is the loop's own: an error, a `return`, a code
    /// the loop does not absorb, and a `break` or `continue` at a level above
    /// 0, which the loop sees as a `return` (`return -code break` in a
    /// procedure's loop leaves the procedure).
    Leave,
}

/// What a loop yields when it completes normally ([`LoopResult::of`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LoopResult {
    /// The empty string, whatever its body did (`foreach`, `foreachLine`).
    Empty,
    /// The list of the results of the iterations whose body completed
    /// normally (`lmap`): an iteration that ends in `continue` contributes
    /// nothing, and `break` ends the collection with what was collected.
    Collected,
    /// A result the declaration does not state: a pack's loop.
    Unstated,
}

impl IterationPlan {
    /// What the loop does after its body completes with `completion`: the
    /// plan's completion protocol read for that completion. A normal
    /// completion goes on to the next iteration; a code the protocol absorbs,
    /// seen at level 0, is `continue`'s step or, for `break`, the loop's end;
    /// everything else leaves the loop with the body's completion. A plan
    /// whose protocol absorbs nothing leaves on every completion but the
    /// normal one.
    #[must_use]
    pub fn step(&self, completion: &CompletionOutcome) -> LoopStep {
        let absorbed: &[CompletionCode] = match &self.completion {
            CompletionProtocol::Absorb(codes) => codes,
            _ => &[],
        };
        match completion {
            CompletionOutcome::Normal => LoopStep::Next,
            CompletionOutcome::Code { code, level: 0, .. } if absorbed.contains(code) => {
                if *code == CompletionCode::Break {
                    LoopStep::Exit
                } else {
                    LoopStep::Skip
                }
            }
            CompletionOutcome::Code { .. } | CompletionOutcome::Error { .. } => LoopStep::Leave,
        }
    }
}

impl LoopResult {
    /// The loop's result once it completes normally, given what its
    /// iterations yielded in order — the body's result of each iteration
    /// that stepped [`LoopStep::Next`] — rendered as `target` renders a list.
    /// A collection is exact when every yielded value is, and the target
    /// decides the rendering (a first element that starts with `#` is quoted
    /// from 8.5); otherwise it is an unproven list.
    #[must_use]
    pub fn of(
        self,
        yielded: &[ExactValueOrUnavailable],
        target: &TargetSemantics,
    ) -> ExactValueOrUnavailable {
        match self {
            Self::Empty => ExactValueOrUnavailable::exact_text(""),
            Self::Collected => yielded
                .iter()
                .map(|value| match value {
                    ExactValueOrUnavailable::Exact(value) => value.as_str().ok(),
                    ExactValueOrUnavailable::Unavailable(_) => None,
                })
                .collect::<Option<Vec<&str>>>()
                .and_then(|elements| target.render_list(&elements))
                .map_or_else(
                    || {
                        ExactValueOrUnavailable::Unavailable(FactBounds {
                            existence: Existence::Bound(BindingKind::Scalar),
                            intrep: Some(TclType::List),
                            shape: None,
                            segments: None,
                            taint: None,
                        })
                    },
                    ExactValueOrUnavailable::exact_text,
                ),
            Self::Unstated => ExactValueOrUnavailable::unproven_string(),
        }
    }
}

/// The iteration specialisation: a loop over lists, a counted loop or a
/// conditional one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IterationSemantics {
    /// Whether the loop collects each iteration's body result (`lmap`).
    pub collects: bool,
    /// What the loop iterates.
    iterates: Iterates,
}

/// What a loop iterates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Iterates {
    /// One list, or several in lockstep.
    Lists,
    /// A start script, a condition and a step script.
    Counted,
    /// A condition alone.
    Condition,
}

impl IterationSemantics {
    /// A loop over one list, or several in lockstep; `collects` for `lmap`.
    #[must_use]
    pub const fn over_lists(collects: bool) -> Self {
        Self {
            collects,
            iterates: Iterates::Lists,
        }
    }

    /// A counted loop: a start script, a condition and a step script.
    #[must_use]
    pub const fn counted() -> Self {
        Self {
            collects: false,
            iterates: Iterates::Counted,
        }
    }

    /// A loop on a condition alone.
    #[must_use]
    pub const fn conditional() -> Self {
        Self {
            collects: false,
            iterates: Iterates::Condition,
        }
    }
}

impl CommandSemantics for IterationSemantics {
    fn identity(&self) -> &'static str {
        match (self.iterates, self.collects) {
            (Iterates::Lists, true) => "iterate:lmap",
            (Iterates::Lists, false) => "iterate:foreach",
            (Iterates::Counted, _) => "iterate:for",
            (Iterates::Condition, _) => "iterate:while",
        }
    }

    fn conditional_source_paired_loop_handler(
        &self,
    ) -> Option<crate::iteration_entry::ConditionalSourcePairedLoopHandler> {
        (self.iterates == Iterates::Lists && !self.collects)
            .then_some(crate::iteration_entry::CONDITIONAL_SOURCE_PAIRED_LOOP_HANDLER)
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::None {
            reason: NoRouteReason::Unauthored,
        }
    }

    fn structure(&self, input: &dyn AnalysisInputs) -> PlanAnswer {
        let view = input.invocation();
        match (self.iterates, view.layout) {
            // A counted or conditional loop's header is a branch, never a
            // call: only its source words are asked for a plan.
            (Iterates::Counted | Iterates::Condition, InvocationLayout::LoopHeader { .. }) => {
                PlanAnswer::NoStructure
            }
            (Iterates::Counted, InvocationLayout::Source) => self.counted_plan(input),
            (Iterates::Condition, InvocationLayout::Source) => self.condition_plan(input),
            (Iterates::Lists, InvocationLayout::LoopHeader { binders }) => {
                // One iterable per plan; a multi-list header is several
                // iterables stepping in lockstep, which the plan does not
                // yet describe.
                if view.operands.len() != 1 {
                    return PlanAnswer::Declined(DeclineReason::Unsupported);
                }
                PlanAnswer::Iterate(IterationPlan {
                    binders: binders
                        .iter()
                        .map(|name| Binder {
                            name: BinderName::Declared(name.clone()),
                            kind: BindingKind::Scalar,
                        })
                        .collect(),
                    iterable: IterableKind::List(OperandId(0)),
                    body: None,
                    exit: ExitRule::Exhaustion,
                    zero_iterations_bind: false,
                    completion: CompletionProtocol::Absorb(LOOP_ABSORBED),
                    result: self.result(),
                })
            }
            (Iterates::Lists, InvocationLayout::Source) => self.source_plan(input),
        }
    }
}

impl IterationSemantics {
    /// What the loop yields: `lmap` collects its body's results, `foreach`
    /// yields the empty string.
    const fn result(self) -> LoopResult {
        if self.collects {
            LoopResult::Collected
        } else {
            LoopResult::Empty
        }
    }

    /// The plan of `foreach varList list ?varList list …? body` in its source
    /// layout: one binder per name of each var-list word, in order, over one
    /// list or several stepped in lockstep — each pass takes the next elements
    /// of every list, and a list used up supplies the empty string, until
    /// every list is — with the body run in the caller's frame, `break` and
    /// `continue` absorbed, and no binder bound when every list is empty. A
    /// var-list the analysis does not know exactly names no binders.
    fn source_plan(self, input: &dyn AnalysisInputs) -> PlanAnswer {
        let view = input.invocation();
        let first = view.argument_offset;
        let words = view.operands.len().saturating_sub(first);
        // One pair or more and the body: the command's own arity.
        if words < 3 || words.is_multiple_of(2) {
            return PlanAnswer::Declined(DeclineReason::WrongRepresentation);
        }
        let mut binders = Vec::new();
        let mut groups = Vec::new();
        for pair in 0..(words - 1) / 2 {
            let names = match var_list(input, OperandId(first + 2 * pair)) {
                Ok(names) => names,
                Err(reason) => return PlanAnswer::Declined(reason),
            };
            groups.push(ListGroup {
                binders: names.len(),
                list: OperandId(first + 2 * pair + 1),
            });
            binders.extend(names.into_iter().map(|name| Binder {
                name: BinderName::Declared(name),
                kind: BindingKind::Scalar,
            }));
        }
        let iterable = match groups.as_slice() {
            [one] => IterableKind::List(one.list),
            _ => IterableKind::Lockstep(groups),
        };
        PlanAnswer::Iterate(IterationPlan {
            binders,
            iterable,
            body: Some(BodyPlan {
                body: OperandId(first + words - 1),
                frame: FrameLevel::Relative(0),
            }),
            exit: ExitRule::Exhaustion,
            zero_iterations_bind: false,
            completion: CompletionProtocol::Absorb(LOOP_ABSORBED),
            result: self.result(),
        })
    }

    /// The plan of `for start test next body`: the start script runs once in
    /// the caller's frame, the condition is tested before every pass and ends
    /// the loop when false, and the step script runs after every pass whose
    /// body completes normally or with `continue`; `break` ends the loop,
    /// from the body or the step script alike. Nothing is bound per pass.
    /// The plan counts the words and names them by position; it reads none
    /// of their text.
    fn counted_plan(self, input: &dyn AnalysisInputs) -> PlanAnswer {
        let view = input.invocation();
        let first = view.argument_offset;
        if view.operands.len().saturating_sub(first) != 4 {
            return PlanAnswer::Declined(DeclineReason::WrongRepresentation);
        }
        PlanAnswer::Iterate(IterationPlan {
            binders: Vec::new(),
            iterable: IterableKind::Counted {
                init: OperandId(first),
                condition: OperandId(first + 1),
                next: OperandId(first + 2),
            },
            body: Some(BodyPlan {
                body: OperandId(first + 3),
                frame: FrameLevel::Relative(0),
            }),
            exit: ExitRule::FalseCondition,
            zero_iterations_bind: false,
            completion: CompletionProtocol::Absorb(LOOP_ABSORBED),
            result: self.result(),
        })
    }

    /// The plan of `while test body`: the condition is tested before every
    /// pass and ends the loop when false. Nothing is bound per pass.
    fn condition_plan(self, input: &dyn AnalysisInputs) -> PlanAnswer {
        let view = input.invocation();
        let first = view.argument_offset;
        if view.operands.len().saturating_sub(first) != 2 {
            return PlanAnswer::Declined(DeclineReason::WrongRepresentation);
        }
        PlanAnswer::Iterate(IterationPlan {
            binders: Vec::new(),
            iterable: IterableKind::Condition(OperandId(first)),
            body: Some(BodyPlan {
                body: OperandId(first + 1),
                frame: FrameLevel::Relative(0),
            }),
            exit: ExitRule::FalseCondition,
            zero_iterations_bind: false,
            completion: CompletionProtocol::Absorb(LOOP_ABSORBED),
            result: self.result(),
        })
    }
}

/// The names a var-list word binds: its exact value read as a list. An empty
/// or malformed var-list is the command's error.
fn var_list(input: &dyn AnalysisInputs, id: OperandId) -> Result<Vec<String>, DeclineReason> {
    let names = match input.operand(id, FactDomain::ExactValue) {
        FactView::Exact(value, _) => match String::from_utf8(value.bytes) {
            Ok(text) => input
                .context()
                .read_list(&text)
                .map(|names| names.iter().map(ToString::to_string).collect::<Vec<_>>()),
            Err(_) => return Err(DeclineReason::NotText),
        },
        FactView::Top(reason) => return Err(reason),
        FactView::Pending | FactView::Finite(..) | FactView::Domain(_) => {
            return Err(DeclineReason::NotExact);
        }
    };
    names
        .ok()
        .filter(|names| !names.is_empty())
        .ok_or(DeclineReason::WrongRepresentation)
}

#[cfg(test)]
mod tests {
    use tcl_dialect::DialectProfile;

    use super::*;

    fn plan(completion: CompletionProtocol, result: LoopResult) -> IterationPlan {
        IterationPlan {
            binders: Vec::new(),
            iterable: IterableKind::List(OperandId(0)),
            body: None,
            exit: ExitRule::Exhaustion,
            zero_iterations_bind: false,
            completion,
            result,
        }
    }

    fn code(code: CompletionCode, level: u32) -> CompletionOutcome {
        CompletionOutcome::Code {
            code,
            level,
            result: ExactValueOrUnavailable::exact_text(""),
        }
    }

    /// A loop goes on after a normal completion and after `continue`, ends
    /// normally at `break`, and leaves with every other completion of its
    /// body: an error, a `return`, a code of the body's own, and a `break` or
    /// `continue` at a level above 0, which the loop sees as a `return`. A
    /// protocol that absorbs nothing leaves on every code.
    #[test]
    fn the_loop_rule_reads_each_completion_of_its_body() {
        let foreach = plan(CompletionProtocol::Absorb(LOOP_ABSORBED), LoopResult::Empty);
        assert_eq!(foreach.step(&CompletionOutcome::Normal), LoopStep::Next);
        assert_eq!(
            foreach.step(&code(CompletionCode::Continue, 0)),
            LoopStep::Skip
        );
        assert_eq!(
            foreach.step(&code(CompletionCode::Break, 0)),
            LoopStep::Exit
        );
        for (left, level) in [
            (CompletionCode::Break, 1),
            (CompletionCode::Continue, 1),
            (CompletionCode::Return, 1),
            (CompletionCode::Ok, 1),
            (CompletionCode::from_int(5), 0),
        ] {
            assert_eq!(
                foreach.step(&code(left, level)),
                LoopStep::Leave,
                "{left:?} at level {level}"
            );
        }
        assert_eq!(
            foreach.step(&CompletionOutcome::error_unproven(0)),
            LoopStep::Leave
        );
        let none = plan(CompletionProtocol::TclBody, LoopResult::Empty);
        assert_eq!(none.step(&CompletionOutcome::Normal), LoopStep::Next);
        assert_eq!(none.step(&code(CompletionCode::Break, 0)), LoopStep::Leave);
        assert_eq!(
            none.step(&code(CompletionCode::Continue, 0)),
            LoopStep::Leave
        );
    }

    /// `foreach` yields the empty string whatever its iterations yielded;
    /// `lmap` the list of them, rendered as the target renders a list — a
    /// first element that starts with `#` is quoted from 8.5 and bare in 8.4,
    /// which a profile naming no release cannot say — and an unproven list
    /// when one of them is unproven; a pack's loop states none.
    #[test]
    fn a_loop_yields_what_its_result_rule_states() {
        let exact = ExactValueOrUnavailable::exact_text;
        let tcl86 = TargetSemantics::of(DialectProfile::find("tcl8.6"));
        let tcl84 = TargetSemantics::of(DialectProfile::find("tcl8.4"));
        let unnamed = TargetSemantics::of(Some(DialectProfile::plain_tcl()));
        assert_eq!(LoopResult::Empty.of(&[exact("a")], &tcl86), exact(""));
        assert_eq!(
            LoopResult::Collected.of(&[exact("1"), exact("a b"), exact("")], &tcl86),
            exact("1 {a b} {}")
        );
        assert_eq!(LoopResult::Collected.of(&[], &tcl86), exact(""));
        assert_eq!(
            LoopResult::Collected.of(&[exact("#x"), exact("y")], &tcl86),
            exact("{#x} y")
        );
        assert_eq!(
            LoopResult::Collected.of(&[exact("#x"), exact("y")], &tcl84),
            exact("#x y")
        );
        for unproven in [
            LoopResult::Collected.of(&[exact("#x")], &unnamed),
            LoopResult::Collected.of(
                &[exact("1"), ExactValueOrUnavailable::unproven_string()],
                &tcl86,
            ),
            LoopResult::Unstated.of(&[], &tcl86),
        ] {
            assert!(
                matches!(unproven, ExactValueOrUnavailable::Unavailable(_)),
                "{unproven:?}"
            );
        }
    }
}

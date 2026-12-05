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

//! `const`'s one-target write (from 9.0).

use tcl_registry::arg_role::ArgRole;
use tcl_registry::completion::{CompletionCode, CompletionCodeDomain};
use tcl_registry::types::TclType;

use tcl_registry::value_transfer::CommandSemantics;
use tcl_registry::value_transfer::answers::{
    BindingKind, CompletionOutcome, CompletionPath, DependencyEvidence, EvalAnswer, ExactValue,
    ExactValueOrUnavailable, ExistenceOutcome, ExistenceTransfer, InvocationOutcome, RouteIdentity,
    StoreOutcome, TransferAnswer, TypeFacts,
};
use tcl_registry::value_transfer::context::Budget;
use tcl_registry::value_transfer::decline::DeclineReason;
use tcl_registry::value_transfer::inputs::{
    AnalysisInputs, DomainFact, FactDomain, FactView, OperandId, TargetId,
};
use tcl_registry::value_transfer::route::{EvalRoute, NativeEvalId};

use tcl_registry::value_transfer::cell_write::CellWriteSemantics;

/// The calls' normal completion.
const NORMAL: &[CompletionCode] = &[CompletionCode::Ok];

/// The revision of the registry-owned `const` evaluator.
const REVISION: u64 = 1;

/// `const name value` (from 9.0, TIP 677): the creation of a constant,
/// whose value is the program's only where the place is absent. `const`
/// creates its variable only where none exists — over an ordinary variable
/// it raises (`can't make constant "x": variable already exists`), and
/// over a constant it keeps the old value (tclsh 9.0 and 9.1: `const c 5;
/// const c 7; set c` is 5) — so an unbound place is written and any other
/// declines. The call returns the empty string, and on its normal
/// completion the place is bound as a scalar either way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConstWriteSemantics;

/// `const name value`.
pub static CONST_WRITE: ConstWriteSemantics = ConstWriteSemantics;

impl ConstWriteSemantics {
    /// The written place and the value's operand: the one `VarWrite`
    /// operand and the operand after it, last.
    fn form(input: &dyn AnalysisInputs) -> Option<(TargetId, OperandId)> {
        let view = input.invocation();
        let target = view.operands_with_role(ArgRole::VarWrite).next()?;
        let value = OperandId(target.0 + 1);
        (value.0 + 1 == view.operands.len()).then_some((TargetId(target), value))
    }
}

impl CommandSemantics for ConstWriteSemantics {
    fn identity(&self) -> &'static str {
        NativeEvalId::ConstWrite.as_str()
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::Direct {
            id: NativeEvalId::ConstWrite,
        }
    }

    fn transfer(
        &self,
        domain: FactDomain,
        input: &dyn AnalysisInputs,
        _budget: &mut Budget,
    ) -> TransferAnswer {
        let Some((target, _)) = Self::form(input) else {
            return TransferAnswer::Declined(DeclineReason::Unsupported);
        };
        if domain != FactDomain::Existence {
            return TransferAnswer::Generic;
        }
        TransferAnswer::Existence(ExistenceTransfer {
            paths: vec![CompletionPath {
                completion: CompletionCodeDomain::Exact(NORMAL),
                outcomes: vec![(target, ExistenceOutcome::Bind(BindingKind::Scalar))],
            }],
        })
    }

    fn evaluate(&self, input: &dyn AnalysisInputs, _budget: &mut Budget) -> EvalAnswer {
        let Some((target, value)) = Self::form(input) else {
            return EvalAnswer::Declined(DeclineReason::Unsupported);
        };
        let place = match input.place(target.0) {
            Ok(place) => place,
            Err(reason) => return EvalAnswer::Declined(reason),
        };
        // Only the absent place is a value: an existing variable raises and
        // an existing constant keeps its value, neither of which the route
        // models.
        match input.prior_store(&place, FactDomain::Existence) {
            FactView::Domain(DomainFact::Existence(
                tcl_registry::value_transfer::answers::Existence::Unbound,
            )) => {}
            FactView::Domain(DomainFact::Existence(
                tcl_registry::value_transfer::answers::Existence::Pending,
            )) => {
                return EvalAnswer::Pending;
            }
            _ => return EvalAnswer::Declined(DeclineReason::Unsupported),
        }
        let value = match input.operand(value, FactDomain::ExactValue).exact() {
            Ok(value) => value,
            Err(answer) => return answer,
        };
        let written = CellWriteSemantics::type_of(&value);
        EvalAnswer::Evaluated(Box::new(InvocationOutcome {
            completion: CompletionOutcome::Normal,
            nested_writes: Vec::new(),
            result: ExactValueOrUnavailable::Exact(ExactValue::text("")),
            ordered_stores: vec![StoreOutcome::Write { target, value }],
            types: TypeFacts {
                result: Some(TclType::String),
                per_target: vec![(target, written)],
                shapes: Vec::new(),
            },
            evidence: DependencyEvidence {
                route: Some(RouteIdentity {
                    route: CONST_WRITE.route(),
                    implementation: CONST_WRITE.identity(),
                    revision: REVISION,
                }),
                ..DependencyEvidence::default()
            },
        }))
    }
}

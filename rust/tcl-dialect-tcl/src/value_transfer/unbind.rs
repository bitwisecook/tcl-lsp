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

//! `array unset`'s existence transfer.

use tcl_registry::arg_role::ArgRole;
use tcl_registry::completion::{CompletionCode, CompletionCodeDomain};

use tcl_registry::value_transfer::CommandSemantics;
use tcl_registry::value_transfer::answers::{
    BindingKind, CompletionPath, Existence, ExistenceOutcome, ExistenceTransfer, TransferAnswer,
};
use tcl_registry::value_transfer::context::Budget;
use tcl_registry::value_transfer::decline::NoRouteReason;
use tcl_registry::value_transfer::inputs::{
    AnalysisInputs, DomainFact, FactDomain, FactView, TargetId,
};
use tcl_registry::value_transfer::route::EvalRoute;

/// The calls' normal completion.
const NORMAL: &[CompletionCode] = &[CompletionCode::Ok];

/// `array unset arrayName ?pattern?`: the pattern-less form unsets the
/// array as `unset` does, but only an array — over a scalar or an absent
/// name the command does nothing and never raises (tclsh 8.4 to 9.1: `set
/// s 1; array unset s` leaves `s`) — so the transfer reads the place's
/// prior fact: an array is unbound, a scalar or an absent place preserved,
/// and a place that may be either keeps the generic widening. With a
/// pattern the matching elements go and the array itself stays, so its
/// place is preserved; which elements went is the elements' may-write,
/// which the SSA's element definitions carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ArrayUnsetSemantics;

/// `array unset arrayName ?pattern?`.
pub static ARRAY_UNSET: ArrayUnsetSemantics = ArrayUnsetSemantics;

impl CommandSemantics for ArrayUnsetSemantics {
    fn identity(&self) -> &'static str {
        "array-unset"
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::None {
            reason: NoRouteReason::Unauthored,
        }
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
        let view = input.invocation();
        let Some(target) = view.operands_with_role(ArgRole::VarWrite).next() else {
            return TransferAnswer::Generic;
        };
        let Ok(place) = input.place(target) else {
            return TransferAnswer::Generic;
        };
        let patterned = view.operands.len() > target.0 + 1;
        let outcome = if patterned {
            ExistenceOutcome::Preserve
        } else {
            match input.prior_store(&place, FactDomain::Existence) {
                FactView::Domain(DomainFact::Existence(Existence::Bound(BindingKind::Array))) => {
                    ExistenceOutcome::Unbind
                }
                FactView::Domain(DomainFact::Existence(
                    Existence::Bound(BindingKind::Scalar)
                    | Existence::Unbound
                    | Existence::MayBound
                    | Existence::Pending,
                )) => ExistenceOutcome::Preserve,
                _ => return TransferAnswer::Generic,
            }
        };
        TransferAnswer::Existence(ExistenceTransfer {
            paths: vec![CompletionPath {
                completion: CompletionCodeDomain::Exact(NORMAL),
                outcomes: vec![(TargetId(target), outcome)],
            }],
        })
    }
}

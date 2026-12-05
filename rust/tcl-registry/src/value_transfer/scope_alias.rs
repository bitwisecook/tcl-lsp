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

//! The binders that link a local to a cell another frame holds — `global`,
//! `variable`, `my variable` and `sharedvar` — and `info default`, which
//! writes a procedure parameter's default
//! (`docs/design/compiler/value-transfers.md` § *Existence*, the entry
//! state, and § *Proc-level transfer summaries*).
//!
//! A linked local's existence and value are its cell's, which code outside
//! the frame may change, so the declaration states the plan — which operands
//! it links, and where the cells live — and no value: the local enters
//! may-bound. `info default` is evaluated where the analyser proves the
//! procedure and the parameter it names.

use crate::arg_role::ArgRole;

use super::CommandSemantics;
use super::answers::{AliasFrame, PlanAnswer, ScopeAliasPlan};
use super::decline::NoRouteReason;
use super::inputs::AnalysisInputs;
use super::route::EvalRoute;

/// A declaration that links each local its `VarWrite` operands name to a cell
/// in `frame`.
#[derive(Debug, Clone, Copy)]
pub struct ScopeAliasSemantics {
    /// Where the linked cells live.
    pub frame: AliasFrame,
    /// The specialisation's identity.
    pub identity: &'static str,
}

impl CommandSemantics for ScopeAliasSemantics {
    fn identity(&self) -> &'static str {
        self.identity
    }

    /// The local's value is the linked cell's, which another frame holds.
    fn route(&self) -> EvalRoute {
        EvalRoute::None {
            reason: NoRouteReason::Declared,
        }
    }

    fn structure(&self, input: &dyn AnalysisInputs) -> PlanAnswer {
        PlanAnswer::ScopeAlias(ScopeAliasPlan {
            locals: input
                .invocation()
                .operands_with_role(ArgRole::VarWrite)
                .collect(),
            frame: self.frame,
        })
    }

    fn alias_frame(&self) -> Option<AliasFrame> {
        Some(self.frame)
    }
}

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

//! Conditional source operation coverage, independently of successful execution.

use crate::side_effects::SideEffect;
use crate::{
    EffectFootprint, StateTransitions, TransitionEffectCoverage, TransitionEffectCoverages,
};
use tcl_native_model::InvocationDialect;

/// Registry-authored coverage of a primitive's conditional result transitions.
/// Only the registered source resolver can construct this metadata.
#[derive(Debug, Clone)]
pub struct SourceResultTransitionCoverage {
    pub(crate) transitions: StateTransitions,
    pub(crate) coverage: TransitionEffectCoverages,
    pub(crate) legacy_effects: &'static [SideEffect],
}
impl SourceResultTransitionCoverage {
    /// Describe an operation's transitions and covered legacy effects.
    #[must_use]
    pub fn new(
        transitions: StateTransitions,
        coverage: &'static [TransitionEffectCoverage],
        legacy_effects: &'static [SideEffect],
    ) -> Self {
        let mut selected = TransitionEffectCoverages::default();
        selected.extend(coverage);
        Self {
            transitions,
            coverage: selected,
            legacy_effects,
        }
    }
}

/// Independent runtime premises retained by every conditional source operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceOperationObligation {
    /// The original Registry implementation is selected at this source point.
    OriginalHandler,
    /// Existing dispatch, name-lookup and execution observers remain applicable.
    ObserverApplicability,
    /// Conditional result transitions do not prove that execution reached OK.
    ResultCompletion,
}

/// One complete original source operation and its result-qualified effect split.
/// The full footprint is retained; no mutation or observer debt is erased.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthoredSourceOperationContinuation {
    pub(crate) descriptor: String,
    pub(crate) selectors: Vec<&'static str>,
    pub(crate) form: Option<&'static str>,
    pub(crate) dispatch_dependencies: crate::DispatchDependencies,
    pub(crate) words: Vec<String>,
    pub(crate) dialect: InvocationDialect,
    pub(crate) effects: EffectFootprint,
    pub(crate) residual: EffectFootprint,
    pub(crate) result_transitions: StateTransitions,
    pub(crate) coverage: TransitionEffectCoverages,
}
impl AuthoredSourceOperationContinuation {
    /// Exact selected Registry metadata label, without handler identity.
    #[must_use]
    pub fn descriptor(&self) -> &str {
        &self.descriptor
    }
    /// Actual selected subcommand path, without reconstructing its spelling.
    #[must_use]
    pub fn selectors(&self) -> &[&'static str] {
        &self.selectors
    }
    /// Actual selected form, independently of sibling form vocabulary.
    #[must_use]
    pub const fn form(&self) -> Option<&'static str> {
        self.form
    }
    /// Registry dispatch dependencies remain independent of result coverage.
    #[must_use]
    pub const fn dispatch_dependencies(&self) -> crate::DispatchDependencies {
        self.dispatch_dependencies
    }
    /// Complete source-value vector, including its original effective head.
    #[must_use]
    pub fn words(&self) -> &[String] {
        &self.words
    }
    /// Independently supplied source argument grammar.
    #[must_use]
    pub const fn dialect(&self) -> InvocationDialect {
        self.dialect
    }
    /// Full raw effects before any declaration-qualified result split.
    #[must_use]
    pub const fn effects(&self) -> &EffectFootprint {
        &self.effects
    }
    /// Noncovered synchronous dependencies; reads remain independent premises.
    #[must_use]
    pub const fn residual(&self) -> &EffectFootprint {
        &self.residual
    }
    /// Source result intentions, never a committed state or Normal outcome.
    #[must_use]
    pub const fn result_transitions(&self) -> &StateTransitions {
        &self.result_transitions
    }
    /// Exact declaration sources/domains represented by result transitions.
    #[must_use]
    pub const fn result_coverage(&self) -> &TransitionEffectCoverages {
        &self.coverage
    }
    /// Unmet premises remain explicit even when no synchronous body is present.
    #[must_use]
    pub const fn obligations(&self) -> &'static [SourceOperationObligation] {
        &[
            SourceOperationObligation::OriginalHandler,
            SourceOperationObligation::ObserverApplicability,
            SourceOperationObligation::ResultCompletion,
        ]
    }
}

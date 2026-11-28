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

//! Purpose-separated original expression function occurrences.

use std::sync::Arc;

/// An original function occurrence, independently of actual dispatch authority.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SourceMathInvocation {
    /// Original expression source instance.
    pub origin: Arc<tcl_names::origin::SourceOriginId>,
    /// Original function AST start in that source instance.
    pub site: u32,
    /// Function spelling from the checked original expression tree.
    pub function: String,
    purpose: SourceMathInvocationPurpose,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum SourceMathInvocationPurpose {
    Reached(Box<super::SourceImplicitMathInvocation>),
    Conditional(Box<SourceConditionalMathInvocation>),
}

/// A checked expression occurrence requiring independent dispatch validation.
/// It contains no actual function registration, native header or CPP receipt.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SourceConditionalMathInvocation {
    expression: super::expression_preparation::SourceConditionalExpressionEvaluation,
    arity: usize,
}

impl SourceConditionalMathInvocation {
    /// Exact original declaration or expression evaluation frame.
    #[must_use]
    pub fn frame(&self) -> &tcl_names::variable::VariableExecutionFrame {
        self.expression.frame()
    }

    /// Original typed namespace owner, independently of printed names.
    #[must_use]
    pub fn namespace_context(&self) -> &tcl_names::namespace::SourceNamespaceKey {
        self.expression.namespace_context()
    }

    /// Original checked expression bytes and source identity.
    #[must_use]
    pub fn source(&self) -> &tcl_names::origin::ExecutedScriptSource {
        self.expression.source()
    }

    /// Original AST argument count; it does not establish function identity.
    #[must_use]
    pub const fn arity(&self) -> usize {
        self.arity
    }
}

impl SourceMathInvocation {
    pub(crate) fn from_reached(proof: super::SourceImplicitMathInvocation) -> Self {
        Self {
            origin: Arc::clone(&proof.origin),
            site: proof.site,
            function: proof.function.clone(),
            purpose: SourceMathInvocationPurpose::Reached(Box::new(proof)),
        }
    }

    pub(super) fn from_conditional(
        expression: super::expression_preparation::SourceConditionalExpressionEvaluation,
        function: &str,
        site: u32,
        arity: usize,
    ) -> Self {
        Self {
            origin: Arc::clone(&expression.source().origin),
            site,
            function: function.to_owned(),
            purpose: SourceMathInvocationPurpose::Conditional(Box::new(
                SourceConditionalMathInvocation { expression, arity },
            )),
        }
    }

    /// Actual reached dispatch evidence. Conditional topology always declines.
    #[must_use]
    pub fn reached(&self) -> Option<&super::SourceImplicitMathInvocation> {
        match &self.purpose {
            SourceMathInvocationPurpose::Reached(proof)
                if self.origin == proof.origin
                    && self.site == proof.site
                    && self.function == proof.function
                    && proof.command_binding.as_ref().is_none_or(|binding| {
                        binding.runtime_reachability()
                            != super::SourceRuntimeReachability::Conditional
                    }) =>
            {
                Some(proof)
            }
            SourceMathInvocationPurpose::Reached(_)
            | SourceMathInvocationPurpose::Conditional(_) => None,
        }
    }

    /// Checked original topology with an unmet actual binding obligation.
    #[must_use]
    pub fn conditional(&self) -> Option<&SourceConditionalMathInvocation> {
        match &self.purpose {
            SourceMathInvocationPurpose::Conditional(proof)
                if self.origin == proof.expression.source().origin
                    && proof.expression.tree().function_calls().into_iter().any(
                        |(function, offset, arity)| {
                            function == self.function
                                && proof.expression.source().base().checked_add(offset)
                                    == Some(self.site)
                                && arity == proof.arity
                        },
                    ) =>
            {
                Some(proof)
            }
            SourceMathInvocationPurpose::Conditional(_)
            | SourceMathInvocationPurpose::Reached(_) => None,
        }
    }

    #[doc(hidden)]
    #[must_use]
    pub fn fixed_prerequisite(
        &self,
    ) -> Option<&tcl_runtime_api::native_compilation::NativeMathFunctionPrerequisite> {
        self.reached()?.fixed_prerequisite.as_ref()
    }
}

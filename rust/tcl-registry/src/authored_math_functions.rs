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

//! Explicit authored Tcl 8.4 function preparation, separate from native tables.

use tcl_runtime_api::expression_policy::{
    AuthoredMathFunctionProvider, ExpressionEvaluationPolicy,
};
use tcl_syntax::expr::parser::{CheckedExprParse, NativeExprSyntaxDiagnostic};

/// Logical preparation failure; no variant supplies native compiler admission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthoredFunctionPreparationError {
    /// Checked authored syntax or fixed-function argument contract rejected.
    Rejected(NativeExprSyntaxDiagnostic<Vec<u8>>),
    /// The installed logical policy or original source cannot support this query.
    Unavailable,
}

/// Select only an explicitly installed, internally consistent authored provider.
/// Native expression policies and parsing/numeric capabilities alone decline.
#[must_use]
pub fn provider(policy: &ExpressionEvaluationPolicy) -> Option<AuthoredMathFunctionProvider> {
    let selected = policy.authored_functions?;
    let mut expected = crate::native_expression_program::authored_expression_evaluation_policy(
        policy.profile.profile(),
        tcl_native_model::LogicalExpressionParseProvider::Tcl84CoreSimulation,
        policy.numeric_simulation,
    )?;
    expected.authored_functions = Some(selected);
    (expected == *policy && policy.numeric_simulation.is_some()).then_some(selected)
}

/// Exact fixed arity of a function supplied by the authored core implementation.
/// A missing name proves only absence in this explicit simulation surface.
#[must_use]
pub fn arity(selected: AuthoredMathFunctionProvider, name: &str) -> Option<usize> {
    use AuthoredMathFunctionProvider::Tcl84Core;
    match selected {
        Tcl84Core => {
            let arity = crate::try_installed()?
                .surface("tcl")?
                .hooks
                .authored_fixed_math_arity?;
            arity(name)
        }
    }
}

/// Validate original logical syntax and all fixed-function names/arity before
/// operand execution. Pure compiler geometry is reused without acquiring its
/// native registration, child compiler, literal or result-header permissions.
///
/// # Errors
/// Returns a logical rejection or typed unavailability for foreign policy/source.
pub fn prepare(
    source: &[u8],
    policy: &ExpressionEvaluationPolicy,
) -> Result<tcl_syntax::expr::NativeExprNode, AuthoredFunctionPreparationError> {
    use crate::native_compilation::{
        NativeExpressionCompilerStep, NativeMathFunctionResolution, expression_compiler_visits,
    };
    let selected = provider(policy).ok_or(AuthoredFunctionPreparationError::Unavailable)?;
    let tree = match tcl_syntax::expr::parser::parse_expr_bytes_checked_with_context(
        source,
        &policy.context,
    ) {
        CheckedExprParse::Parsed(tree) => tree,
        CheckedExprParse::ProvedSyntaxFailure(error) => {
            let diagnostic = error
                .native_diagnostic_bytes_with_context(source, &policy.context)
                .ok_or(AuthoredFunctionPreparationError::Unavailable)?;
            return Err(AuthoredFunctionPreparationError::Rejected(diagnostic));
        }
        CheckedExprParse::Unsupported(_) => {
            return Err(AuthoredFunctionPreparationError::Unavailable);
        }
    };
    let mut visits = Vec::new();
    // Reuse only the pure function traversal. An empty script inventory cannot
    // issue child compiler visits or convert this authored lookup to native proof.
    expression_compiler_visits(
        &tree,
        &[],
        &mut |name| {
            arity(selected, name).map_or(NativeMathFunctionResolution::Absent, |arity| {
                NativeMathFunctionResolution::Known { arity }
            })
        },
        &mut visits,
    );
    // Without script visits, the traversal records only its first refusal.
    if let Some(step) = visits.into_iter().next() {
        match step {
            NativeExpressionCompilerStep::Failure(failure) => {
                let message = failure
                    .message
                    .ok_or(AuthoredFunctionPreparationError::Unavailable)?;
                return Err(AuthoredFunctionPreparationError::Rejected(
                    NativeExprSyntaxDiagnostic {
                        message: message.into_bytes(),
                        error_code: failure.error_code.map(String::into_bytes),
                    },
                ));
            }
            NativeExpressionCompilerStep::Unknown => {
                return Err(AuthoredFunctionPreparationError::Unavailable);
            }
            NativeExpressionCompilerStep::Script(_) => unreachable!("no script inventory"),
        }
    }
    Ok(tree)
}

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

//! Regroup a braced expression by operator precedence: make every grouping
//! explicit, or drop the parentheses the parse does not need. Both rewrites
//! are re-parsed under the document's expression grammar (F5 word operators
//! included) and offered only when the tree is unchanged.

use tcl_diagnostics::analyser::AnalysisResult;

use super::{RefactorEdit, Refactoring};
use crate::ActionKind;
use tcl_ide_model::expr_context::source_expression_operand_at;

fn rewrite(
    source: &str,
    cursor: u32,
    analysis: &AnalysisResult,
    title: &str,
    render: impl Fn(&tcl_syntax::expr::OriginalSourceExpression) -> Option<String>,
) -> Option<Refactoring> {
    let operand = source_expression_operand_at(source, analysis, cursor)?;
    let content = operand.content_span()?;
    let expression = operand.original_expression(source, analysis)?;
    let text = expression.source();
    let lead = text.len() - text.trim_start().len();
    let trail = text.len() - text.trim_end().len();
    let new_text = render(&expression)?;
    let proposal = Refactoring {
        title: title.to_owned(),
        edits: vec![RefactorEdit {
            start: content.start() + u32::try_from(lead).ok()?,
            end: content.end() - u32::try_from(trail).ok()?,
            new_text,
        }],
        kind: ActionKind::RefactorRewrite,
        data_group: None,
        disabled: None,
    };
    proposal.check_replacement(source, |replacement| {
        expression.same_parse_as(replacement).then_some(())
    })?;
    Some(proposal)
}

/// Parenthesise every operator's operands in the braced expression at
/// `cursor`, so the grouping no longer depends on precedence.
#[must_use]
pub fn parenthesise_expression(
    source: &str,
    cursor: u32,
    analysis: &AnalysisResult,
) -> Option<Refactoring> {
    rewrite(
        source,
        cursor,
        analysis,
        "Parenthesise expression by precedence",
        tcl_syntax::expr::OriginalSourceExpression::fully_parenthesised,
    )
}

/// Remove the parentheses in the braced expression at `cursor` that
/// precedence makes redundant.
#[must_use]
pub fn remove_redundant_parens(
    source: &str,
    cursor: u32,
    analysis: &AnalysisResult,
) -> Option<Refactoring> {
    rewrite(
        source,
        cursor,
        analysis,
        "Remove redundant parentheses",
        tcl_syntax::expr::OriginalSourceExpression::without_redundant_parens,
    )
}

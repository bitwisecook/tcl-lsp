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

//! `SsaSourceView`: the positioned queries over a built function (definitions, reaching bindings, reads and their contents). The original-source selectors at a built unit are `tcl_compiler::ssa_source_view`'s.

use super::{SsaFunction, Symbol};
use std::collections::HashMap;
use tcl_binding::command_binding::cfg::BlockId;
use tcl_binding::command_binding::ir::CommandTokens;

mod definitions;
mod expression_reads;
mod reaching_bindings;
mod word_reads;

pub use definitions::{
    OriginalFreshScalarAssignmentProposal, OriginalFreshScalarVariableProposal,
    OriginalSsaDefinitionName,
};
pub use expression_reads::SsaIncomingSlotRead;
pub use word_reads::SsaReadRepresentationAdvice;
pub(super) use word_reads::source_read_place;
pub use word_reads::{SsaReadContents, SsaReadPresenceAlternatives};

/// Read-only SSA source-name lookup at an optional exact execution point.
/// Unpositioned compatibility queries succeed only for a unique proved binding.
#[derive(Clone, Copy)]
pub struct SsaSourceView<'a> {
    pub(super) ssa: &'a SsaFunction,
    point: Option<(BlockId, usize)>,
}

impl<'a> SsaSourceView<'a> {
    /// Whether this query selects one operation rather than compatibility-wide bindings.
    #[must_use]
    pub const fn is_positioned(self) -> bool {
        self.point.is_some()
    }

    /// Query only bindings proved unique over the whole function.
    #[must_use]
    pub const fn unpositioned(ssa: &'a SsaFunction) -> Self {
        Self { ssa, point: None }
    }

    /// Query bindings reaching one statement's evaluation.
    #[must_use]
    pub const fn at_statement(ssa: &'a SsaFunction, block: BlockId, index: usize) -> Self {
        Self {
            ssa,
            point: Some((block, index)),
        }
    }

    /// Query bindings reaching one terminator.
    #[must_use]
    pub const fn at_terminator(ssa: &'a SsaFunction, block: BlockId) -> Self {
        Self::at_statement(ssa, block, usize::MAX)
    }

    /// The selected statement (`usize::MAX` for the terminator), or `None`
    /// for an unpositioned query.
    #[must_use]
    pub const fn point(self) -> Option<(BlockId, usize)> {
        self.point
    }

    /// Return the selected function's SSA value tables.
    #[must_use]
    pub const fn function(self) -> &'a SsaFunction {
        self.ssa
    }

    /// Iterate source spellings with their proved symbols; missing positioned facts yield no names.
    pub fn source_symbols(self) -> impl Iterator<Item = (&'a str, Symbol)> {
        self.source_names()
            .into_iter()
            .flat_map(|names| names.iter().map(|(name, &symbol)| (name.as_str(), symbol)))
            .chain(
                self.point
                    .is_none()
                    .then_some(&self.ssa.var_to_symbol)
                    .into_iter()
                    .flat_map(|names| names.iter().map(|(name, &symbol)| (name.as_str(), symbol))),
            )
    }

    /// Resolve a source spelling using the selected proof context.
    #[must_use]
    pub fn symbol(self, name: &str) -> Option<Symbol> {
        self.point.map_or_else(
            || self.ssa.var_symbol(name),
            |(block, index)| self.ssa.var_symbol_at(block, index, name),
        )
    }

    /// Original words retained at this exact operation; absent provenance stays absent.
    #[must_use]
    pub fn source_tokens(self) -> Option<&'a CommandTokens> {
        let (block, index) = self.point?;
        self.ssa
            .point_contexts
            .as_ref()?
            .source_tokens_at(block, index)
    }

    /// Reaching source spellings for a positioned query; absence is not a fallback.
    #[must_use]
    pub fn source_names(self) -> Option<&'a HashMap<String, Symbol>> {
        self.point
            .and_then(|(block, index)| self.ssa.source_symbols_at(block, index))
    }
}

impl<'a> From<&'a SsaFunction> for SsaSourceView<'a> {
    fn from(ssa: &'a SsaFunction) -> Self {
        Self::unpositioned(ssa)
    }
}

/// The literal receiver name an original written argument states at `span`,
/// when exactly one effective argument carries it.
#[must_use]
pub fn original_written_source_variable_name(
    words: &tcl_binding::registry_invocation::source_structure::OriginalRegistryWords,
    written: usize,
    span: tcl_lexer::Span,
) -> Option<&str> {
    let mut selected = words
        .origins()
        .iter()
        .enumerate()
        .filter_map(|(effective, origin)| {
            (*origin
                == tcl_binding::registry_invocation::InvocationWordOrigin::Written(
                    written.checked_add(1)?,
                ))
            .then(|| effective.checked_sub(1))
            .flatten()
        });
    let argument = selected.next()?;
    if selected.next().is_some() || words.operands().get(argument)?.as_ref()?.span() != span {
        return None;
    }
    std::str::from_utf8(words.arguments().get(argument)?.literal_bytes()?).ok()
}

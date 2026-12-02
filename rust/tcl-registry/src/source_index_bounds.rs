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

//! Conditional source index advice, independently of native dispatch or values.

/// Literal container/index relationship declared by a selected source schema.
/// The descriptor grants no handler identity, successful result or current value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SourceIndexBounds {
    /// Descend through a literal list using each original index operand.
    ListIndex,
    /// Select a list slice using first and last indices.
    ListRange,
    /// Replace a list slice using first and last indices.
    ListReplace,
    /// Select one character from a literal string.
    StringIndex,
    /// Select a string slice using first and last indices.
    StringRange,
    /// Replace a string slice using first and last indices.
    StringReplace,
    /// Insert into a string using one index and one payload operand.
    StringInsert,
}

impl SourceIndexBounds {
    /// Complete authoring vocabulary.
    pub const ALL: &'static [Self] = &[
        Self::ListIndex,
        Self::ListRange,
        Self::ListReplace,
        Self::StringIndex,
        Self::StringRange,
        Self::StringReplace,
        Self::StringInsert,
    ];

    /// Exact source shapes on this operation's post-selector count axis.
    /// Runtime argument acceptance remains independent.
    #[must_use]
    pub const fn accepts_argument_count(self, count: usize) -> bool {
        match self {
            Self::ListIndex => count >= 2,
            Self::ListRange | Self::StringRange | Self::StringInsert => count == 3,
            Self::ListReplace => count >= 3,
            Self::StringIndex => count == 2,
            Self::StringReplace => count == 3 || count == 4,
        }
    }

    /// The relationship a call has: the one its command or subcommand
    /// declares, else the one its semantic operation implies.
    #[must_use]
    pub const fn selected(
        declared: Option<Self>,
        operation: crate::SemanticOperationId,
    ) -> Option<Self> {
        match declared {
            Some(declared) => Some(declared),
            None => Self::from_operation(operation),
        }
    }

    /// Which of `count` post-selector operands are indices: every operand
    /// after the list for `lindex`, the first and last of a range or
    /// replacement, the one index of `string index` / `string insert`.
    #[must_use]
    pub fn index_operands(self, count: usize) -> std::ops::Range<usize> {
        match self {
            Self::ListIndex => 1..count,
            Self::ListRange | Self::ListReplace | Self::StringRange | Self::StringReplace => {
                1..count.min(3)
            }
            Self::StringIndex | Self::StringInsert => 1..count.min(2),
        }
    }

    pub(crate) const fn from_operation(operation: crate::SemanticOperationId) -> Option<Self> {
        use crate::{IntrinsicId as I, SemanticOperationId as O};
        match operation {
            O::Intrinsic(I::ListIndex) => Some(Self::ListIndex),
            O::Intrinsic(I::ListRange) => Some(Self::ListRange),
            O::Intrinsic(I::ListReplace) => Some(Self::ListReplace),
            O::Intrinsic(I::StringIndex) => Some(Self::StringIndex),
            O::Intrinsic(I::StringRange) => Some(Self::StringRange),
            O::Intrinsic(I::StringReplace) => Some(Self::StringReplace),
            _ => None,
        }
    }
}

/// Selected source index relationship and its original effective operands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceIndexBoundsInvocation {
    /// Descriptor-selected conditional relationship.
    pub operation: SourceIndexBounds,
    /// Original post-head operands after any selected member selector.
    pub arguments: std::ops::Range<usize>,
    /// Independently retained grammar and character rules, if supplied.
    pub dialect: Option<tcl_native_model::InvocationDialect>,
}

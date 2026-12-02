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

//! One invocation word's source-level value knowledge.

/// The source-level knowledge available for one Tcl invocation word.
///
/// Only [`Self::Literal`] exposes a logical string. [`Self::KnownBytes`]
/// retains an independently produced native byte value without a Unicode
/// projection. Neither facet certifies an object, source word or execution
/// binding; computed source spelling such as `$kind` is never a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InvocationWord<'w> {
    /// A word whose Tcl value is known to be exactly this literal string.
    Literal(&'w str),
    /// One actual argv operand with an exact native byte value. This carries
    /// neither logical text nor a native object, name or compiler receipt.
    KnownBytes(&'w [u8]),
    /// One non-expanded argv word whose value is produced by substitution.
    Dynamic,
    /// One substituted argv word whose non-empty literal prefix proves its
    /// evaluated value cannot begin with `-` and therefore cannot be a
    /// leading option. For example, `"prefix-$value"` remains dynamic as a
    /// value, but it cannot select a command option before the known
    /// positional layout.
    DynamicNonOption,
    /// A single evaluated variable-name value with a proved literal array root
    /// and an unknown element. No complete string or element value is exposed.
    ArrayElementName {
        /// Literal root before the first opening parenthesis in the value.
        root: &'w str,
    },
    /// A `{*}` word whose evaluated Tcl list contributes an unknown number of
    /// argv entries.
    Expanded,
    /// A source region whose word and argv shape are unavailable to this
    /// resolver.
    Opaque,
}

/// The non-value classification of an [`InvocationWord`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InvocationWordKind {
    /// The word has a known literal value.
    Literal,
    /// The native byte value is known, without a logical string projection.
    KnownBytes,
    /// The word's value is computed by substitution.
    Dynamic,
    /// The word expands a runtime Tcl list into argv entries.
    Expanded,
    /// The source region has no reliable word or argv representation.
    Opaque,
}

impl<'w> InvocationWord<'w> {
    /// Return this word's known Tcl value, if and only if it is literal.
    #[must_use]
    pub const fn literal(self) -> Option<&'w str> {
        match self {
            Self::Literal(value) => Some(value),
            Self::KnownBytes(_)
            | Self::Dynamic
            | Self::DynamicNonOption
            | Self::ArrayElementName { .. }
            | Self::Expanded
            | Self::Opaque => None,
        }
    }

    /// Borrow the exact native byte facet, without encoding a logical string.
    #[must_use]
    pub const fn native_bytes(self) -> Option<&'w [u8]> {
        match self {
            Self::KnownBytes(value) => Some(value),
            _ => None,
        }
    }

    /// Return the source knowledge category without exposing a non-literal
    /// spelling as a runtime value.
    #[must_use]
    pub const fn kind(self) -> InvocationWordKind {
        match self {
            Self::Literal(_) => InvocationWordKind::Literal,
            Self::KnownBytes(_) => InvocationWordKind::KnownBytes,
            Self::Dynamic | Self::DynamicNonOption | Self::ArrayElementName { .. } => {
                InvocationWordKind::Dynamic
            }
            Self::Expanded => InvocationWordKind::Expanded,
            Self::Opaque => InvocationWordKind::Opaque,
        }
    }

    /// Whether this source word is guaranteed to contribute exactly one argv
    /// entry after evaluation.
    #[must_use]
    pub const fn has_exactly_one_argv_entry(self) -> bool {
        matches!(
            self,
            Self::Literal(_)
                | Self::KnownBytes(_)
                | Self::Dynamic
                | Self::DynamicNonOption
                | Self::ArrayElementName { .. }
        )
    }

    /// Whether the evaluated word has a stable first character other than an option dash.
    #[must_use]
    pub fn proves_non_option(self) -> bool {
        match self {
            Self::DynamicNonOption => true,
            Self::KnownBytes(value) => value.first().is_some_and(|first| *first != b'-'),
            Self::ArrayElementName { root } => !root.starts_with('-'),
            _ => false,
        }
    }
}

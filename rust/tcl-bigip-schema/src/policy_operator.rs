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

//! Historical condition operators in the BIG-IP model.

/// A named condition operation recognised by a historical policy parser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyOperator {
    /// Equality comparison.
    Equals,
    /// Substring comparison.
    Contains,
    /// Prefix comparison.
    StartsWith,
    /// Suffix comparison.
    EndsWith,
    /// Regular-expression comparison.
    Matches,
    /// Strict numeric upper bound.
    Less,
    /// Strict numeric lower bound.
    Greater,
    /// Inclusive numeric upper bound.
    LessOrEqual,
    /// Inclusive numeric lower bound.
    GreaterOrEqual,
    /// Inequality token accepted by the standalone value reader.
    NotEqual,
    /// Presence test accepted by the stanza reader.
    Exists,
    /// Absence test accepted by the stanza reader.
    Missing,
}

impl PolicyOperator {
    fn from_token(token: &str) -> Option<Self> {
        Some(match token {
            "equals" => Self::Equals,
            "contains" => Self::Contains,
            "starts-with" => Self::StartsWith,
            "ends-with" => Self::EndsWith,
            "matches" => Self::Matches,
            "less" => Self::Less,
            "greater" => Self::Greater,
            "less-or-equal" => Self::LessOrEqual,
            "greater-or-equal" => Self::GreaterOrEqual,
            "not-equal" => Self::NotEqual,
            "exists" => Self::Exists,
            "missing" => Self::Missing,
            _ => return None,
        })
    }

    /// Recognise an exact operator of a standalone policy condition value.
    #[must_use]
    pub fn from_value_token(token: &str) -> Option<Self> {
        Self::from_token(token).filter(|op| !matches!(op, Self::Exists | Self::Missing))
    }

    /// Recognise an exact operator of a policy condition in a configuration stanza.
    #[must_use]
    pub fn from_stanza_token(token: &str) -> Option<Self> {
        Self::from_token(token).filter(|op| *op != Self::NotEqual)
    }
}

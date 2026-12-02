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

//! Typed conditional source path algebra, independent of native execution.

/// Authored source operation supported by the shared navigation algebra.
/// Its descriptor supplies no runtime handler, current filename, filesystem
/// state or successful evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SourcePathOperation {
    /// Join argument values in the explicit slash-form path algebra.
    Join,
    /// Select the parent directory of one argument value.
    Dirname,
    /// Lexically normalise one anchored argument value.
    Normalize,
    /// Use the document filename independently supplied by the consumer.
    ScriptPath,
    /// A single-element list whose canonical spelling leaves the value intact.
    SingletonList,
}

impl SourcePathOperation {
    /// Complete authoring vocabulary.
    pub const ALL: &'static [Self] = &[
        Self::Join,
        Self::Dirname,
        Self::Normalize,
        Self::ScriptPath,
        Self::SingletonList,
    ];

    /// Exact argument cardinality supported by the source algebra.
    /// Runtime arity and evaluation remain independent.
    #[must_use]
    pub const fn accepts_argument_count(self, count: usize) -> bool {
        match self {
            Self::Join => count >= 1,
            Self::Dirname | Self::Normalize | Self::SingletonList => count == 1,
            Self::ScriptPath => count == 0,
        }
    }
}

/// Selected operation and effective post-head values from one source schema.
/// The range includes genuine bound/prefix values after its member selector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourcePathInvocation {
    /// The descriptor's conditional source algebra operation.
    pub operation: SourcePathOperation,
    /// Exact effective post-head argument ordinals, excluding the selector.
    pub arguments: std::ops::Range<usize>,
}

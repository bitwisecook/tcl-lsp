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

//! The receipt parameter: the binding-issued proofs a model record carries
//! without inspecting them. Binding implements [`Receipts`] once and names
//! the records through its own aliases.

use std::fmt::Debug;
use std::hash::Hash;

use crate::procedure::{ParamDef, SourceFormalCountProjection};

/// The receipt types binding issues for the records in this crate.
pub trait Receipts: 'static {
    /// An authored source publication with its naming coordinates.
    type Command: SourceCommandReceipt + Clone + Debug + PartialEq + Eq + Hash;
    /// A declaration's formal count contract.
    type FormalCount: FormalCountReceipt + Clone + Debug + PartialEq + Eq;
}

/// What a record reads from an authored publication receipt.
pub trait SourceCommandReceipt {
    /// The callable source spelling, when publication and lookup round-trip.
    fn source_spelling(&self) -> Option<String>;
}

/// What a record reads from a formal count receipt.
pub trait FormalCountReceipt {
    /// Count metadata for a declaration header with these display formals.
    /// A computed parameter list projects to [`SourceFormalCountProjection::unknown`].
    fn projection(&self, params: &[ParamDef], computed: bool) -> SourceFormalCountProjection;
}

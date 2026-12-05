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
///
/// The marker itself is a plain value type, so the records' derived
/// `Clone`, `Debug` and equality hold for every implementation.
pub trait Receipts: 'static + Clone + Debug + PartialEq + Eq {
    /// An authored source publication with its naming coordinates.
    type Command: SourceCommandReceipt + Clone + Debug + PartialEq + Eq + Hash;
    /// A declaration's formal count contract.
    type FormalCount: FormalCountReceipt + Clone + Debug + PartialEq + Eq;
    /// An original command lookup with its caller geometry.
    type Lookup: Clone + Debug + PartialEq + Eq;
    /// An independently produced original name with its naming units.
    type NameInput: Clone + Debug + PartialEq + Eq + Hash;
}

/// The original-source ledgers a [`ClassDef`](crate::class_def::ClassDef)
/// carries. The record reads them only to merge two records of one class.
pub trait ClassReceipts: Receipts {
    /// Counted member declarations and their ordered effects.
    type MemberLedger: ClassLedger;
    /// Nameless lifecycle declarations.
    type SpecialMemberLedger: ClassLedger;
    /// Property source names, kinds and accessor bodies.
    type PropertyLedger: ClassLedger;
    /// Relation operands and receiver effects.
    type RelationLedger: ClassLedger;
}

/// One original-source ledger of a class record.
pub trait ClassLedger: Default + Clone + Debug + PartialEq + Eq {
    /// Take `other`'s declarations; `other_ran_second` says whose words ran
    /// later, so whose declarations replace on a conflict.
    fn absorb(&mut self, other: &Self, other_ran_second: bool);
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
